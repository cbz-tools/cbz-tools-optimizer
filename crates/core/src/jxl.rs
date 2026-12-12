use std::io::Cursor;

use ::jxl::api::{
    AlphaMode, Endianness, Event, JxlBasicInfo, JxlColorEncoding, JxlColorProfile, JxlColorType,
    JxlDataFormat, JxlDecoder, JxlDecoderOptions, JxlOutputBuffer, JxlPixelFormat,
};
use ::jxl::image::{Image as JxlImageBuffer, ImageDataType, Rect as JxlRect};
use anyhow::Result;
use image::{DynamicImage, ImageDecoder, ImageReader};

pub(crate) const MAX_JXL_PIXELS: usize = 60_000_000;
const MAX_JXL_JPEG_PIXELS: usize = 60_000_000;
const MAX_JXL_PIXEL_BUFFER_BYTES: usize = 256 * 1024 * 1024;
const MAX_CONTAINER_BOXES: usize = 1024;
const MAX_JBRD_MARKERS: usize = 64;
const MAX_JPEG_DIAGNOSTIC_MARKERS: usize = 512;
const MAX_JPEG_DIAGNOSTIC_BYTES: usize = 1024 * 1024;

pub(crate) enum JpegReconstruction {
    Restored(Vec<u8>),
    Unavailable(String),
}

fn check_jxl_area(width: usize, height: usize, max_pixels: usize) -> Result<usize> {
    anyhow::ensure!(
        width > 0 && height > 0,
        "JPEG XL image has empty dimensions"
    );
    let pixels = width
        .checked_mul(height)
        .ok_or_else(|| anyhow::anyhow!("JPEG XL image dimensions overflow"))?;
    anyhow::ensure!(
        pixels <= max_pixels,
        "JPEG XL image is too large ({width}x{height}, limit {max_pixels} pixels)"
    );
    Ok(pixels)
}

pub(crate) fn check_jxl_source_dimensions(
    width: usize,
    height: usize,
    channels: usize,
    bytes_per_sample: usize,
    entry_name: &str,
) -> Result<()> {
    let pixels = check_jxl_area(width, height, MAX_JXL_PIXELS)?;
    let decoded_bytes = pixels
        .checked_mul(channels)
        .and_then(|samples| samples.checked_mul(bytes_per_sample))
        .ok_or_else(|| anyhow::anyhow!("Image byte size overflow for {entry_name}"))?;
    anyhow::ensure!(
        decoded_bytes <= MAX_JXL_PIXEL_BUFFER_BYTES,
        "Image is too large for JPEG XL pixel encoding ({entry_name}; limit {} decoded bytes)",
        MAX_JXL_PIXEL_BUFFER_BYTES
    );
    Ok(())
}

pub(crate) fn inspect_image_source(data: &[u8], entry_name: &str) -> Result<Option<Vec<u8>>> {
    let reader = ImageReader::new(Cursor::new(data)).with_guessed_format()?;
    let mut decoder = reader.into_decoder()?;
    let (width, height) = decoder.dimensions();
    let channels = usize::from(decoder.color_type().bytes_per_pixel());
    check_jxl_source_dimensions(width as usize, height as usize, channels, 1, entry_name)?;
    Ok(decoder.icc_profile()?)
}

pub(crate) fn encode_jxl_from_jpeg(data: &[u8], entry_name: &str) -> Result<Vec<u8>> {
    let decoder = match image::codecs::jpeg::JpegDecoder::new(Cursor::new(data)) {
        Ok(decoder) => decoder,
        Err(error) => {
            let profile = classify_jpeg_source_header(data);
            return Err(jpeg_source_failure(
                "source header probe",
                "not accepted by the JPEG header probe",
                &profile,
                &format!("JPEG header check failed: {error}"),
            ));
        }
    };
    let (width, height) = decoder.dimensions();
    if let Err(error) = check_jxl_area(width as usize, height as usize, MAX_JXL_JPEG_PIXELS) {
        let profile = classify_jpeg_source_header(data);
        return Err(jpeg_source_failure(
            "source dimension guard",
            "header parsed, but dimensions were rejected by the pixel cap",
            &profile,
            &format!("{error:#}"),
        ));
    }

    let config = jixel::JpegTranscodeConfig::default().with_num_threads(1);
    let encoded = match jixel::encode_jpeg_lossless_with_config(data, &config) {
        Ok(encoded) => encoded,
        Err(error) => {
            let profile = classify_jpeg_source_header(data);
            return Err(jpeg_source_failure(
                "jixel encoding",
                "accepted by the JPEG header probe and dimension guard",
                &profile,
                &format!("JPEG XL lossless JPEG transcode failed: {error}"),
            ));
        }
    };
    let restored = match reconstruct_jpeg(&encoded) {
        JpegReconstruction::Restored(restored) => restored,
        JpegReconstruction::Unavailable(reason) => {
            let profile = classify_jpeg_source_header(data);
            return Err(jpeg_source_failure(
                "generated XL/JBRD verification",
                "accepted by the JPEG header probe and dimension guard",
                &profile,
                &format!(
                    "JPEG XL output cannot safely restore the original JPEG bytes for {entry_name}: {reason}"
                ),
            ));
        }
    };
    if restored != data {
        let profile = classify_jpeg_source_header(data);
        return Err(jpeg_source_failure(
            "restored/source byte comparison",
            "accepted by the JPEG header probe and dimension guard",
            &profile,
            &format!(
                "JPEG XL output cannot restore the original JPEG bytes exactly ({entry_name}); the JPEG uses an unsupported reconstruction form (source_bytes={}, restored_bytes={})",
                data.len(),
                restored.len()
            ),
        ));
    }
    Ok(encoded)
}

fn jpeg_source_failure(
    stage: &str,
    source_header_status: &str,
    profile: &JpegSourceProfile,
    reason: &str,
) -> anyhow::Error {
    anyhow::anyhow!(
        "JPEG -> JPEG XL {stage} failed (source header {source_header_status}; coding={}, chroma sampling={}): {reason}",
        profile.coding,
        profile.sampling
    )
}

struct JpegSourceProfile {
    coding: &'static str,
    sampling: String,
}

#[derive(Clone, Copy)]
struct JpegSourceFrame {
    marker: u8,
    component_count: usize,
    sampling: [(u8, u8); 4],
    arithmetic_marker: bool,
}

fn classify_jpeg_source_header(data: &[u8]) -> JpegSourceProfile {
    let Some(frame) = read_jpeg_source_frame(data) else {
        return JpegSourceProfile {
            coding: "unknown",
            sampling: "unknown".to_owned(),
        };
    };

    let arithmetic_sof = matches!(frame.marker, 0xc9..=0xcb | 0xcd..=0xcf);
    let coding = if arithmetic_sof || frame.arithmetic_marker {
        "arithmetic-coded"
    } else {
        match frame.marker {
            0xc0 => "baseline sequential",
            0xc1 => "extended sequential",
            0xc2 => "progressive",
            0xc3 => "lossless sequential",
            0xc5 => "differential sequential",
            0xc6 => "differential progressive",
            0xc7 => "differential lossless",
            _ => "unknown",
        }
    };
    JpegSourceProfile {
        coding,
        sampling: describe_jpeg_sampling(frame),
    }
}

fn read_jpeg_source_frame(data: &[u8]) -> Option<JpegSourceFrame> {
    let data = data.get(..data.len().min(MAX_JPEG_DIAGNOSTIC_BYTES))?;
    if data.get(..2)? != [0xff, 0xd8] {
        return None;
    }

    let mut offset = 2usize;
    let mut frame = None;
    let mut arithmetic_marker = false;
    for _ in 0..MAX_JPEG_DIAGNOSTIC_MARKERS {
        if data.get(offset) != Some(&0xff) {
            return None;
        }
        while data.get(offset) == Some(&0xff) {
            offset = offset.checked_add(1)?;
        }
        let marker = *data.get(offset)?;
        offset = offset.checked_add(1)?;
        if marker == 0xda {
            let segment_end = jpeg_segment_end(data, offset)?;
            if segment_end > data.len() {
                return None;
            }
            return frame.map(|mut frame: JpegSourceFrame| {
                frame.arithmetic_marker = arithmetic_marker;
                frame
            });
        }
        if matches!(marker, 0xd8 | 0xd9 | 0x00 | 0x01 | 0xd0..=0xd7) {
            return None;
        }
        let segment_end = jpeg_segment_end(data, offset)?;
        let segment_length = u16::from_be_bytes([*data.get(offset)?, *data.get(offset + 1)?]);
        let payload = data.get(offset + 2..segment_end)?;
        if marker == 0xcc {
            arithmetic_marker = true;
        }
        if is_jpeg_sof(marker) {
            if frame.is_some() || payload.len() < 6 {
                return None;
            }
            let component_count = usize::from(payload[5]);
            if component_count == 0 || payload.len() < 6 + component_count.checked_mul(3)? {
                return None;
            }
            let mut sampling = [(0, 0); 4];
            for (index, component) in payload[6..6 + component_count * 3]
                .as_chunks::<3>()
                .0
                .iter()
                .enumerate()
            {
                if index < sampling.len() {
                    let horizontal = component[1] >> 4;
                    let vertical = component[1] & 0x0f;
                    if !(1..=4).contains(&horizontal) || !(1..=4).contains(&vertical) {
                        return None;
                    }
                    sampling[index] = (horizontal, vertical);
                }
            }
            frame = Some(JpegSourceFrame {
                marker,
                component_count,
                sampling,
                arithmetic_marker,
            });
        }
        if usize::from(segment_length) < 2 || segment_end <= offset {
            return None;
        }
        offset = segment_end;
    }
    None
}

fn jpeg_segment_end(data: &[u8], length_offset: usize) -> Option<usize> {
    let length = usize::from(u16::from_be_bytes([
        *data.get(length_offset)?,
        *data.get(length_offset.checked_add(1)?)?,
    ]));
    (length >= 2)
        .then_some(length)
        .and_then(|length| length_offset.checked_add(length))
        .filter(|&end| end <= data.len())
}

fn is_jpeg_sof(marker: u8) -> bool {
    matches!(marker, 0xc0..=0xcf) && !matches!(marker, 0xc4 | 0xc8 | 0xcc)
}

fn describe_jpeg_sampling(frame: JpegSourceFrame) -> String {
    if frame.component_count == 1 {
        return "monochrome".to_owned();
    }
    if frame.component_count != 3 {
        return format!("unknown ({} components)", frame.component_count);
    }
    let (y_h, y_v) = frame.sampling[0];
    let (cb_h, cb_v) = frame.sampling[1];
    let (cr_h, cr_v) = frame.sampling[2];
    if (cb_h, cb_v) != (cr_h, cr_v)
        || cb_h == 0
        || cb_v == 0
        || y_h < cb_h
        || y_v < cb_v
        || y_h % cb_h != 0
        || y_v % cb_v != 0
    {
        return "unknown (nonstandard component sampling)".to_owned();
    }
    let (h_ratio, v_ratio) = (y_h / cb_h, y_v / cb_v);
    match (h_ratio, v_ratio) {
        (1, 1) => "4:4:4".to_owned(),
        (2, 1) => "4:2:2".to_owned(),
        (2, 2) => "4:2:0".to_owned(),
        (1, 2) => "4:4:0".to_owned(),
        (4, 1) => "4:1:1".to_owned(),
        (4, 2) => "4:1:0".to_owned(),
        (1, 4) => "4:4:1".to_owned(),
        _ => format!("other (Y {y_h}x{y_v}, chroma {cb_h}x{cb_v})"),
    }
}

pub(crate) fn reconstruct_jpeg(data: &[u8]) -> JpegReconstruction {
    let marker_profile = match read_jbrd_marker_profile(data) {
        JbrdMarkerProfileResult::Safe(profile) => profile,
        JbrdMarkerProfileResult::Unavailable(reason) => {
            return JpegReconstruction::Unavailable(format!(
                "generated XL JBRD marker inspection unavailable: {reason}"
            ));
        }
    };
    if let Err(error) = preflight_jxl_header(data) {
        return JpegReconstruction::Unavailable(format!(
            "generated XL decoder preflight failed: {error:#}"
        ));
    }
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        reconstruct_jpeg_with_malmal(data, marker_profile)
    })) {
        Ok(result) => result,
        Err(_) => JpegReconstruction::Unavailable(
            "malmal-jxl-oxide reconstruction panicked; using pixel fallback".to_owned(),
        ),
    }
}

#[derive(Clone, Copy)]
struct JbrdMarkerProfile {
    is_gray: bool,
    frame_marker: u8,
}

enum JbrdMarkerProfileResult {
    Safe(JbrdMarkerProfile),
    Unavailable(&'static str),
}

fn reconstruct_jpeg_with_malmal(
    data: &[u8],
    marker_profile: JbrdMarkerProfile,
) -> JpegReconstruction {
    // Builder::read stops once the image frame is complete, which may leave
    // valid trailing Exif/XMP boxes unread. Feed the whole container first.
    let load = || -> Result<malmal_reconstruct::JxlImage> {
        let mut input = malmal_reconstruct::JxlImage::builder().build_uninit();
        anyhow::ensure!(
            input.feed_bytes(data).map_err(anyhow::Error::from_boxed)? == data.len(),
            "JPEG XL container was not consumed to its end"
        );
        let malmal_reconstruct::InitializeResult::Initialized(mut image) =
            input.try_init().map_err(anyhow::Error::from_boxed)?
        else {
            anyhow::bail!("incomplete JPEG XL header");
        };
        image.finalize().map_err(anyhow::Error::from_boxed)?;
        anyhow::ensure!(image.is_loading_done(), "incomplete JPEG XL frame");
        Ok(image)
    };
    let image = match load() {
        Ok(image) => image,
        Err(error) => {
            return JpegReconstruction::Unavailable(format!(
                "generated XL malmal-jxl-oxide full-container read failed: {error:#}"
            ));
        }
    };
    if image.image_header().metadata.animation.is_some() {
        return JpegReconstruction::Unavailable(
            "malmal-jxl-oxide image read identified animated JPEG XL; reconstruction is unsupported"
                .to_owned(),
        );
    }
    if image.num_loaded_frames() != 1 {
        return JpegReconstruction::Unavailable(
            "malmal-jxl-oxide image read did not produce one complete static frame".to_owned(),
        );
    }
    if !matches!(
        image.jpeg_reconstruction_status(),
        malmal_reconstruct::JpegReconstructionStatus::Available
    ) {
        return JpegReconstruction::Unavailable(
            "malmal-jxl-oxide reports JBRD reconstruction status unavailable or invalid".to_owned(),
        );
    }
    match frame_sampling_profile(&image, marker_profile) {
        FrameSamplingProfile::Unsupported => {
            return JpegReconstruction::Unavailable(
                "generated XL JBRD/frame profile is indeterminate or outside the supported sampling set".to_owned(),
            );
        }
        FrameSamplingProfile::Grayscale
        | FrameSamplingProfile::FullColor
        | FrameSamplingProfile::Subsampled => {}
    }
    let mut jpeg = Vec::new();
    match image.reconstruct_jpeg(&mut jpeg) {
        Ok(()) => JpegReconstruction::Restored(jpeg),
        Err(error) => JpegReconstruction::Unavailable(format!(
            "malmal-jxl-oxide JPEG reconstruction failed: {error:#}"
        )),
    }
}

enum FrameSamplingProfile {
    Grayscale,
    FullColor,
    Subsampled,
    Unsupported,
}

fn frame_sampling_profile(
    image: &malmal_reconstruct::JxlImage,
    marker_profile: JbrdMarkerProfile,
) -> FrameSamplingProfile {
    let Some(frame) = image.frame(0) else {
        return FrameSamplingProfile::Unsupported;
    };
    let image_header = image.image_header();
    let grayscale = image_header.metadata.grayscale();
    let frame_header = frame.header();
    if grayscale != marker_profile.is_gray {
        return FrameSamplingProfile::Unsupported;
    }
    if !matches!(marker_profile.frame_marker, 0xc0 | 0xc2) {
        return FrameSamplingProfile::Unsupported;
    }
    if grayscale {
        // A one-channel JPEG transcode may set do_ycbcr even though it has no chroma.
        if frame_header.jpeg_upsampling != [0, 0, 0] {
            return FrameSamplingProfile::Unsupported;
        }
        return FrameSamplingProfile::Grayscale;
    }
    if !frame_header.do_ycbcr {
        return FrameSamplingProfile::Unsupported;
    }

    // jxl-jbr 0.2.1's values describe each YCbCr channel's upsampling shift.
    // Accept only ordinary symmetric profiles, including common 4:2:0 sampling.
    let mut upsampling = frame_header.jpeg_upsampling;
    upsampling.swap(0, 1);
    match upsampling {
        [y, cb, cr] if y == cb && cb == cr && y <= 3 => FrameSamplingProfile::FullColor,
        [1, 0, 0] | [2, 0, 0] | [3, 0, 0] => FrameSamplingProfile::Subsampled,
        _ => FrameSamplingProfile::Unsupported,
    }
}

fn read_jbrd_marker_profile(data: &[u8]) -> JbrdMarkerProfileResult {
    const SIGNATURE: &[u8; 12] = b"\0\0\0\x0cJXL \r\n\x87\n";
    if !data.starts_with(SIGNATURE) {
        return JbrdMarkerProfileResult::Unavailable("JPEG XL has no container-form JBRD data");
    }

    let mut offset = SIGNATURE.len();
    for _ in 0..MAX_CONTAINER_BOXES {
        let Some(header) = data.get(offset..offset.saturating_add(8)) else {
            return JbrdMarkerProfileResult::Unavailable(
                "JPEG XL container ended before a supported JBRD box was found",
            );
        };
        let mut box_size = u64::from(u32::from_be_bytes(header[0..4].try_into().unwrap()));
        let kind = &header[4..8];
        let mut header_size = 8usize;
        if box_size == 1 {
            let Some(extended) = data.get(offset.saturating_add(8)..offset.saturating_add(16))
            else {
                return JbrdMarkerProfileResult::Unavailable(
                    "JPEG XL container has a truncated extended box header",
                );
            };
            box_size = u64::from_be_bytes(extended.try_into().unwrap());
            header_size = 16;
        } else if box_size == 0 {
            box_size = (data.len() - offset) as u64;
        }

        let Ok(box_size) = usize::try_from(box_size) else {
            return JbrdMarkerProfileResult::Unavailable(
                "JPEG XL container box size exceeds addressable memory",
            );
        };
        if box_size < header_size {
            return JbrdMarkerProfileResult::Unavailable(
                "JPEG XL container contains an invalid box size",
            );
        }
        let Some(box_end) = offset
            .checked_add(box_size)
            .filter(|end| *end <= data.len())
        else {
            return JbrdMarkerProfileResult::Unavailable(
                "JPEG XL container contains a truncated box",
            );
        };
        let payload_start = offset + header_size;
        let payload = &data[payload_start..box_end];
        if kind == b"jbrd" {
            return read_jbrd_marker_prefix(payload);
        }
        if kind == b"brob" && payload.starts_with(b"jbrd") {
            return JbrdMarkerProfileResult::Unavailable(
                "compressed JBRD marker data cannot be safely inspected",
            );
        }
        if box_end == data.len() {
            return JbrdMarkerProfileResult::Unavailable(
                "JPEG XL container has no supported JBRD box",
            );
        }
        offset = box_end;
    }
    JbrdMarkerProfileResult::Unavailable(
        "JPEG XL container exceeded the bounded box scan while searching for JBRD",
    )
}

fn read_jbrd_marker_prefix(payload: &[u8]) -> JbrdMarkerProfileResult {
    let mut bits = JbrdPrefixReader::new(payload);
    let Some(is_gray) = bits.read_bits(1).map(|value| value != 0) else {
        return JbrdMarkerProfileResult::Unavailable("JBRD marker prefix is truncated");
    };
    let mut markers = Vec::with_capacity(4);
    loop {
        if markers.len() >= MAX_JBRD_MARKERS {
            return JbrdMarkerProfileResult::Unavailable(
                "JBRD marker prefix exceeded the bounded marker count",
            );
        }
        let Some(marker) = bits.read_bits(6).map(|value| value as u8 + 0xc0) else {
            return JbrdMarkerProfileResult::Unavailable("JBRD marker prefix is truncated");
        };
        markers.push(marker);
        if marker == 0xd9 {
            break;
        }
    }

    let Some((frame_marker, _)) = supported_jpeg_markers(&markers) else {
        return JbrdMarkerProfileResult::Unavailable(
            "JBRD contains unsupported marker ordering or an unknown JPEG marker profile",
        );
    };
    JbrdMarkerProfileResult::Safe(JbrdMarkerProfile {
        is_gray,
        frame_marker,
    })
}

fn supported_jpeg_markers(markers: &[u8]) -> Option<(u8, usize)> {
    let mut frame_marker = None;
    let mut scan_count = 0usize;
    let mut saw_dri = false;
    for &marker in markers {
        match marker {
            0xe0..=0xef | 0xfe => {}
            // Quantization and Huffman tables may be introduced before the
            // frame or between scans. Their serialized payload is held in
            // JBRD separately from this bounded marker prefix.
            0xdb | 0xc4 => {}
            0xc0 | 0xc2 if frame_marker.is_none() && scan_count == 0 => {
                frame_marker = Some(marker);
            }
            0xdd if frame_marker.is_some() && !saw_dri => saw_dri = true,
            0xda if frame_marker.is_some() => scan_count += 1,
            0xd9 => {
                return frame_marker
                    .map(|frame| (frame, scan_count))
                    .filter(|(_, scans)| *scans > 0);
            }
            // Other SOFs, intermarkers, and unknown layouts remain excluded.
            _ => return None,
        }
    }
    None
}

struct JbrdPrefixReader<'a> {
    data: &'a [u8],
    bit_offset: usize,
}

impl<'a> JbrdPrefixReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            bit_offset: 0,
        }
    }

    fn read_bits(&mut self, bit_count: usize) -> Option<u32> {
        let end = self.bit_offset.checked_add(bit_count)?;
        if end > self.data.len().checked_mul(8)? {
            return None;
        }
        let mut value = 0u32;
        for bit in 0..bit_count {
            let offset = self.bit_offset + bit;
            let byte = *self.data.get(offset / 8)?;
            value |= u32::from((byte >> (offset % 8)) & 1) << bit;
        }
        self.bit_offset = end;
        Some(value)
    }
}

pub(crate) struct DecodedJxl {
    pub image: DynamicImage,
    pub icc_profile: Option<Vec<u8>>,
}

pub(crate) fn decode_jxl_image(data: &[u8]) -> Result<DynamicImage> {
    decode_jxl_image_with_profile(data).map(|decoded| decoded.image)
}

pub(crate) fn decode_jxl_image_with_profile(data: &[u8]) -> Result<DecodedJxl> {
    let mut options = JxlDecoderOptions::default();
    options.sample_limit = Some(MAX_JXL_JPEG_PIXELS.saturating_mul(4).saturating_add(1));
    options.alpha_mode = AlphaMode::Unpremultiplied;
    let mut decoder = JxlDecoder::new(options);
    let mut input = data;
    let basic_info = read_basic_info(&mut decoder, &mut input)?;
    let (width, height, color_channels, has_alpha) = validate_basic_info(&decoder, &basic_info)?;
    let channels = color_channels + usize::from(has_alpha);
    let color_type = match (color_channels, has_alpha) {
        (1, false) => JxlColorType::Grayscale,
        (1, true) => JxlColorType::GrayscaleAlpha,
        (3, false) => JxlColorType::Rgb,
        (3, true) => JxlColorType::Rgba,
        _ => anyhow::bail!("JPEG XL uses an unsupported color channel layout"),
    };
    let num_extra_channels = basic_info.extra_channels.len();

    match basic_info.bit_depth {
        ::jxl::api::JxlBitDepth::Int { bits_per_sample } if bits_per_sample <= 8 => {
            check_jxl_output_buffer(width, height, channels, 1)?;
            let format = JxlDataFormat::U8 { bit_depth: 8 };
            decoder.set_pixel_format(JxlPixelFormat {
                color_type,
                color_data_format: Some(format),
                extra_channel_format: vec![None; num_extra_channels],
            })?;
            let icc_profile = output_icc_profile(&decoder, color_channels == 1);
            let pixels =
                decode_jxl_samples::<u8>(&mut decoder, &mut input, width, height, channels)?;
            Ok(DecodedJxl {
                image: dynamic_image_from_jxl_u8(pixels, width, height, color_channels, has_alpha)?,
                icc_profile,
            })
        }
        ::jxl::api::JxlBitDepth::Int { .. } => {
            check_jxl_output_buffer(width, height, channels, 2)?;
            let format = JxlDataFormat::U16 {
                endianness: Endianness::native(),
                bit_depth: 16,
            };
            decoder.set_pixel_format(JxlPixelFormat {
                color_type,
                color_data_format: Some(format),
                extra_channel_format: vec![None; num_extra_channels],
            })?;
            let icc_profile = output_icc_profile(&decoder, color_channels == 1);
            let pixels =
                decode_jxl_samples::<u16>(&mut decoder, &mut input, width, height, channels)?;
            Ok(DecodedJxl {
                image: dynamic_image_from_jxl_u16(
                    pixels,
                    width,
                    height,
                    color_channels,
                    has_alpha,
                )?,
                icc_profile,
            })
        }
        ::jxl::api::JxlBitDepth::Float { .. } => {
            anyhow::ensure!(
                color_channels == 3,
                "JPEG XL floating-point grayscale is not supported by the image buffer path"
            );
            check_jxl_output_buffer(width, height, channels, 4)?;
            let format = JxlDataFormat::F32 {
                endianness: Endianness::native(),
            };
            decoder.set_pixel_format(JxlPixelFormat {
                color_type,
                color_data_format: Some(format),
                extra_channel_format: vec![None; num_extra_channels],
            })?;
            let icc_profile = output_icc_profile(&decoder, color_channels == 1);
            let pixels =
                decode_jxl_samples::<f32>(&mut decoder, &mut input, width, height, channels)?;
            Ok(DecodedJxl {
                image: dynamic_image_from_jxl_f32(pixels, width, height, channels)?,
                icc_profile,
            })
        }
    }
}

fn output_icc_profile(decoder: &JxlDecoder, grayscale: bool) -> Option<Vec<u8>> {
    let profile = decoder.output_color_profile()?;
    let default = JxlColorProfile::Simple(JxlColorEncoding::srgb(grayscale));
    if profile.same_color_encoding(&default) {
        return None;
    }
    profile.try_as_icc().map(|profile| profile.into_owned())
}

fn read_basic_info(decoder: &mut JxlDecoder, input: &mut &[u8]) -> Result<JxlBasicInfo> {
    loop {
        match decoder.process(input, None, None)? {
            Event::BasicInfo => {
                return decoder
                    .basic_info()
                    .cloned()
                    .ok_or_else(|| anyhow::anyhow!("JPEG XL header is incomplete"));
            }
            Event::NeedMoreInput { size_hint } if input.is_empty() => {
                anyhow::bail!("Truncated JPEG XL input (needs {size_hint} more bytes)");
            }
            Event::NeedMoreInput { .. } | Event::FrameHeader | Event::FrameComplete { .. } => {}
            Event::Complete => anyhow::bail!("JPEG XL input contains no image frame"),
        }
    }
}

fn validate_basic_info(
    decoder: &JxlDecoder,
    basic_info: &JxlBasicInfo,
) -> Result<(usize, usize, usize, bool)> {
    anyhow::ensure!(
        basic_info.animation.is_none(),
        "Animated JPEG XL images are not supported"
    );
    let (width, height) = basic_info.size;
    anyhow::ensure!(
        u32::try_from(width).is_ok() && u32::try_from(height).is_ok(),
        "JPEG XL dimensions exceed supported image limits"
    );
    check_jxl_area(width, height, MAX_JXL_JPEG_PIXELS)?;

    let profile = decoder
        .embedded_color_profile()
        .ok_or_else(|| anyhow::anyhow!("JPEG XL color profile is missing"))?;
    let color_channels = match profile {
        JxlColorProfile::Simple(encoding) => encoding.channels(),
        JxlColorProfile::Icc(icc) => match icc.get(16..20) {
            Some(space) if space == b"GRAY" => 1,
            Some(space) if space == b"RGB " => 3,
            _ => anyhow::bail!("JPEG XL ICC profile uses an unsupported color space"),
        },
    };
    anyhow::ensure!(
        matches!(color_channels, 1 | 3),
        "JPEG XL uses an unsupported color channel layout"
    );
    let alpha_count = basic_info
        .extra_channels
        .iter()
        .filter(|channel| channel.ec_type == ::jxl::api::ExtraChannel::Alpha)
        .count();
    anyhow::ensure!(alpha_count <= 1, "JPEG XL has multiple alpha channels");
    anyhow::ensure!(
        basic_info.extra_channels.len() == alpha_count,
        "JPEG XL has unsupported extra channels"
    );
    let has_alpha = alpha_count == 1;
    let sample_count = width
        .checked_mul(height)
        .and_then(|pixels| pixels.checked_mul(color_channels + usize::from(has_alpha)))
        .ok_or_else(|| anyhow::anyhow!("JPEG XL sample count overflow"))?;
    anyhow::ensure!(
        sample_count <= MAX_JXL_JPEG_PIXELS.saturating_mul(4),
        "JPEG XL sample count exceeds the configured limit"
    );
    Ok((width, height, color_channels, has_alpha))
}

fn preflight_jxl_header(data: &[u8]) -> Result<()> {
    let mut options = JxlDecoderOptions::default();
    options.sample_limit = Some(MAX_JXL_JPEG_PIXELS.saturating_mul(4).saturating_add(1));
    let mut decoder = JxlDecoder::new(options);
    let mut input = data;
    let basic_info = read_basic_info(&mut decoder, &mut input)?;
    let (width, height, color_channels, has_alpha) = validate_basic_info(&decoder, &basic_info)?;
    let bytes_per_sample = match basic_info.bit_depth {
        ::jxl::api::JxlBitDepth::Int { bits_per_sample } if bits_per_sample <= 8 => 1,
        ::jxl::api::JxlBitDepth::Int { .. } => 2,
        ::jxl::api::JxlBitDepth::Float { .. } => 4,
    };
    check_jxl_output_buffer(
        width,
        height,
        color_channels + usize::from(has_alpha),
        bytes_per_sample,
    )?;
    Ok(())
}

fn check_jxl_output_buffer(
    width: usize,
    height: usize,
    channels: usize,
    bytes_per_sample: usize,
) -> Result<()> {
    let bytes = width
        .checked_mul(height)
        .and_then(|pixels| pixels.checked_mul(channels))
        .and_then(|samples| samples.checked_mul(bytes_per_sample))
        .ok_or_else(|| anyhow::anyhow!("JPEG XL output buffer size overflow"))?;
    anyhow::ensure!(
        bytes <= MAX_JXL_PIXEL_BUFFER_BYTES,
        "JPEG XL decoded pixel buffer exceeds the {} MiB limit",
        MAX_JXL_PIXEL_BUFFER_BYTES / (1024 * 1024)
    );
    Ok(())
}

fn decode_jxl_samples<T: ImageDataType + Copy>(
    decoder: &mut JxlDecoder,
    input: &mut &[u8],
    width: usize,
    height: usize,
    channels: usize,
) -> Result<JxlImageBuffer<T>> {
    let row_samples = width
        .checked_mul(channels)
        .ok_or_else(|| anyhow::anyhow!("JPEG XL row size overflow"))?;
    let mut pixels = JxlImageBuffer::<T>::new((row_samples, height))?;
    let mut frame_complete = false;
    loop {
        let (event, more_input) = {
            let rect = JxlRect {
                origin: (0, 0),
                size: pixels.size(),
            };
            let mut output =
                JxlOutputBuffer::from_image_rect_mut(pixels.get_rect_mut(rect).into_raw());
            let event = decoder.process(input, Some(std::slice::from_mut(&mut output)), None)?;
            let more_input = !input.is_empty();
            (event, more_input)
        };
        match event {
            Event::FrameHeader => {}
            Event::FrameComplete { has_more_frames } => {
                anyhow::ensure!(
                    !has_more_frames,
                    "Animated JPEG XL images are not supported"
                );
                frame_complete = true;
            }
            Event::Complete => {
                anyhow::ensure!(frame_complete, "JPEG XL input contains no complete frame");
                return Ok(pixels);
            }
            Event::NeedMoreInput { size_hint } if !more_input => {
                anyhow::bail!("Truncated JPEG XL input (needs {size_hint} more bytes)");
            }
            Event::NeedMoreInput { .. } => {}
            Event::BasicInfo => anyhow::bail!("JPEG XL decoder returned duplicate image metadata"),
        }
    }
}

fn dynamic_image_from_jxl_u8(
    pixels: JxlImageBuffer<u8>,
    width: usize,
    height: usize,
    color_channels: usize,
    has_alpha: bool,
) -> Result<DynamicImage> {
    let channels = color_channels + usize::from(has_alpha);
    let mut raw = Vec::with_capacity(width * height * channels);
    for row in 0..height {
        raw.extend_from_slice(pixels.row(row));
    }
    let image = match (color_channels, has_alpha) {
        (1, false) => DynamicImage::ImageLuma8(
            image::GrayImage::from_raw(width as u32, height as u32, raw)
                .ok_or_else(|| anyhow::anyhow!("JPEG XL Luma8 buffer size mismatch"))?,
        ),
        (1, true) => DynamicImage::ImageLumaA8(
            image::GrayAlphaImage::from_raw(width as u32, height as u32, raw)
                .ok_or_else(|| anyhow::anyhow!("JPEG XL LumaA8 buffer size mismatch"))?,
        ),
        (3, false) => DynamicImage::ImageRgb8(
            image::RgbImage::from_raw(width as u32, height as u32, raw)
                .ok_or_else(|| anyhow::anyhow!("JPEG XL RGB8 buffer size mismatch"))?,
        ),
        (3, true) => DynamicImage::ImageRgba8(
            image::RgbaImage::from_raw(width as u32, height as u32, raw)
                .ok_or_else(|| anyhow::anyhow!("JPEG XL RGBA buffer size mismatch"))?,
        ),
        _ => anyhow::bail!("JPEG XL uses an unsupported color channel layout"),
    };
    Ok(image)
}

fn dynamic_image_from_jxl_u16(
    pixels: JxlImageBuffer<u16>,
    width: usize,
    height: usize,
    color_channels: usize,
    has_alpha: bool,
) -> Result<DynamicImage> {
    let channels = color_channels + usize::from(has_alpha);
    let mut raw = Vec::with_capacity(width * height * channels);
    for row in 0..height {
        raw.extend_from_slice(pixels.row(row));
    }
    match (color_channels, has_alpha) {
        (1, false) => Ok(DynamicImage::ImageLuma16(
            image::ImageBuffer::from_raw(width as u32, height as u32, raw)
                .ok_or_else(|| anyhow::anyhow!("JPEG XL Luma16 buffer size mismatch"))?,
        )),
        (1, true) => Ok(DynamicImage::ImageLumaA16(
            image::ImageBuffer::from_raw(width as u32, height as u32, raw)
                .ok_or_else(|| anyhow::anyhow!("JPEG XL LumaA16 buffer size mismatch"))?,
        )),
        (3, false) => Ok(DynamicImage::ImageRgb16(
            image::ImageBuffer::from_raw(width as u32, height as u32, raw)
                .ok_or_else(|| anyhow::anyhow!("JPEG XL RGB16 buffer size mismatch"))?,
        )),
        (3, true) => Ok(DynamicImage::ImageRgba16(
            image::ImageBuffer::from_raw(width as u32, height as u32, raw)
                .ok_or_else(|| anyhow::anyhow!("JPEG XL RGBA16 buffer size mismatch"))?,
        )),
        _ => anyhow::bail!("JPEG XL uses an unsupported color channel layout"),
    }
}

fn dynamic_image_from_jxl_f32(
    pixels: JxlImageBuffer<f32>,
    width: usize,
    height: usize,
    channels: usize,
) -> Result<DynamicImage> {
    let mut raw = Vec::with_capacity(width * height * channels);
    for row in 0..height {
        raw.extend_from_slice(pixels.row(row));
    }
    if channels == 4 {
        Ok(DynamicImage::ImageRgba32F(
            image::ImageBuffer::from_raw(width as u32, height as u32, raw)
                .ok_or_else(|| anyhow::anyhow!("JPEG XL RGBA32F buffer size mismatch"))?,
        ))
    } else {
        Ok(DynamicImage::ImageRgb32F(
            image::ImageBuffer::from_raw(width as u32, height as u32, raw)
                .ok_or_else(|| anyhow::anyhow!("JPEG XL RGB32F buffer size mismatch"))?,
        ))
    }
}

pub(crate) fn encode_jxl_image(
    image: &DynamicImage,
    icc_profile: Option<&[u8]>,
) -> Result<Vec<u8>> {
    let (width, height) = (image.width() as usize, image.height() as usize);
    let pixels = check_jxl_area(width, height, MAX_JXL_PIXELS)?;
    let raw_bytes = pixels
        .checked_mul(image.color().bytes_per_pixel() as usize)
        .ok_or_else(|| anyhow::anyhow!("JPEG XL input buffer size overflow"))?;
    anyhow::ensure!(
        raw_bytes <= MAX_JXL_PIXEL_BUFFER_BYTES,
        "Image exceeds the {} MiB JPEG XL encoding input limit",
        MAX_JXL_PIXEL_BUFFER_BYTES / (1024 * 1024)
    );
    let mut config = jixel::EncodeConfig::default()
        .with_lossless(true)
        .with_num_threads(1);
    if let Some(profile) = icc_profile {
        config = config.with_icc_profile(profile.to_vec());
    }
    let bytes = match image {
        DynamicImage::ImageLuma8(img) => {
            jixel::encode_image_gray(img.as_raw(), width, height, &config)
        }
        DynamicImage::ImageLumaA8(img) => {
            jixel::encode_image_gray_alpha(img.as_raw(), width, height, &config)
        }
        DynamicImage::ImageRgb8(img) => jixel::encode_image(img.as_raw(), width, height, &config),
        DynamicImage::ImageRgba8(img) => {
            jixel::encode_image_with_alpha(img.as_raw(), width, height, &config)
        }
        DynamicImage::ImageLuma16(img) => {
            jixel::encode_image_gray_16bit(img.as_raw(), width, height, &config)
        }
        DynamicImage::ImageLumaA16(img) => {
            jixel::encode_image_gray_alpha_16bit(img.as_raw(), width, height, &config)
        }
        DynamicImage::ImageRgb16(img) => {
            jixel::encode_image_16bit(img.as_raw(), width, height, &config)
        }
        DynamicImage::ImageRgba16(img) => {
            jixel::encode_image_with_alpha_16bit(img.as_raw(), width, height, &config)
        }
        DynamicImage::ImageRgb32F(_) | DynamicImage::ImageRgba32F(_) => anyhow::bail!(
            "JPEG XL lossless pixel output does not support floating-point input samples"
        ),
        _ => anyhow::bail!("Unsupported decoded pixel layout for lossless JPEG XL output"),
    }?;
    Ok(bytes)
}
