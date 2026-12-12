pub mod animated_webp;
pub mod archive;
mod epub;
pub(crate) mod gif;
mod jxl;
pub mod processor;
pub mod resize;

/// Log output mode
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
#[cfg_attr(feature = "clap", derive(clap::ValueEnum))]
pub enum LogMode {
    /// Output to CLI only (default)
    Cli,
    /// No output
    Silent,
    /// Output to both CLI and log file
    Both,
    /// Output to log file only
    File,
}

/// Output file conflict resolution
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
#[cfg_attr(feature = "clap", derive(clap::ValueEnum))]
pub enum OverwriteMode {
    /// Skip if output file already exists (default)
    Skip,
    /// Overwrite existing output file
    Overwrite,
    /// Rename output file if exists: name_new(1).zip, name_new(2).zip ...
    Rename,
}

/// Output image format
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
#[cfg_attr(feature = "clap", derive(clap::ValueEnum))]
pub enum OutputFormat {
    /// Convert all images to JPEG (default)
    Jpeg,
    /// Keep the original format of each image
    Original,
    /// Convert all images to PNG
    Png,
    /// Convert all images to lossless WebP
    Webp,
    /// Convert all images to AVIF
    Avif,
    /// Convert supported static images to lossless JPEG XL
    Jxl,
}

/// Product-level encoding settings for animated WebP entries.
///
/// Animated WebP remains WebP regardless of the archive's selected static
/// output format. Its lossy quality is supplied from the product's common
/// quality setting by each frontend.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct AnimatedWebpOptions {
    /// Compression mode and quality for the animation encoder.
    pub encoding: AnimatedWebpEncoding,
    /// Interpolation used only when the animation canvas is resized.
    #[serde(default)]
    pub resize_filter: AnimatedWebpResizeFilter,
    /// Use libwebp's sharp RGB-to-YUV conversion for lossy animation output.
    pub use_sharp_yuv: bool,
    /// Let libwebp automatically choose the in-loop filtering strength.
    pub autofilter: bool,
    pub filter_strength: i32,
    pub filter_sharpness: i32,
    pub filter_type: i32,
    /// Alpha compression quality (0-100; 100 is lossless alpha).
    pub alpha_quality: u8,
    /// libwebp preprocessing mode. Zero disables temporal-noise-prone dithering.
    pub preprocessing: u8,
    /// Allow libwebp to select lossless or lossy compression per animation frame.
    pub allow_mixed: bool,
    /// Enable libwebp internal encoder threading when available.
    pub thread_level: bool,
    /// Whether the encoder inserts regular independently decodable frames.
    #[serde(default)]
    pub keyframe_policy: AnimatedWebpKeyframePolicy,
    pub kmin: i32,
    pub kmax: i32,
    /// Whether an encoded animation that grows in size is retained or rejected.
    pub output_policy: AnimatedWebpOutputPolicy,
    /// Maximum input bytes accepted for one animated WebP entry.
    pub max_input_bytes: usize,
    /// Maximum decoded canvas area accepted for one animated WebP entry.
    pub max_canvas_pixels: u64,
    /// Maximum stored frames accepted for one animated WebP entry.
    pub max_frame_count: u32,
    /// Maximum duration in milliseconds accepted for one animation sequence.
    pub max_total_duration_ms: u64,
    /// Maximum RGBA bytes accepted for one decoded frame.
    pub max_frame_rgba_bytes: usize,
    /// Maximum RGBA bytes allocated for one resized frame.
    pub max_output_rgba_bytes: usize,
}

/// Compression mode for an animated WebP entry.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub enum AnimatedWebpEncoding {
    Lossy { quality: f32, method: u8 },
    Lossless { method: u8 },
}

/// Resampling filter used when an animated WebP needs geometric resizing.
#[derive(Debug, Clone, Copy, Default, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
#[cfg_attr(feature = "clap", derive(clap::ValueEnum))]
pub enum AnimatedWebpResizeFilter {
    /// Fast and smooth; the compatibility default.
    #[default]
    Bilinear,
    /// Sharper bicubic interpolation, with a small risk of edge halos.
    CatmullRom,
    /// Highest-detail option; slowest and may ring on high-contrast edges.
    Lanczos3,
}

/// Resampling filter used when a static image needs geometric resizing.
#[derive(Debug, Clone, Copy, Default, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
#[cfg_attr(feature = "clap", derive(clap::ValueEnum))]
pub enum ResizeFilter {
    /// Fast and smooth interpolation.
    Bilinear,
    /// Sharper bicubic interpolation, with a small risk of edge halos.
    #[default]
    CatmullRom,
    /// Highest-detail option; slowest and may ring on high-contrast edges.
    Lanczos3,
}

/// Controls regular keyframe insertion for animated WebP output.
#[derive(Debug, Clone, Copy, Default, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
#[cfg_attr(feature = "clap", derive(clap::ValueEnum))]
pub enum AnimatedWebpKeyframePolicy {
    /// Insert independently decodable frames within the configured interval.
    #[default]
    Bounded,
    /// Do not force periodic keyframes; min/max values are ignored.
    Disabled,
}

impl From<AnimatedWebpResizeFilter> for webp_anim::ResizeFilter {
    fn from(value: AnimatedWebpResizeFilter) -> Self {
        match value {
            AnimatedWebpResizeFilter::Bilinear => Self::Bilinear,
            AnimatedWebpResizeFilter::CatmullRom => Self::CatmullRom,
            AnimatedWebpResizeFilter::Lanczos3 => Self::Lanczos3,
        }
    }
}

/// Output-size decision for an animated WebP entry.
#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
#[cfg_attr(feature = "clap", derive(clap::ValueEnum))]
pub enum AnimatedWebpOutputPolicy {
    /// Always write the newly encoded animation.
    AlwaysUseEncoded,
    /// Keep the original entry when encoding would increase its byte size.
    KeepOriginalIfLarger,
}

impl Default for AnimatedWebpOptions {
    fn default() -> Self {
        Self {
            // Resizing necessarily resamples pixels. Re-encode resized
            // animations at high quality so the configured canvas bounds are
            // honored without the extreme size growth of lossless animation.
            encoding: AnimatedWebpEncoding::Lossy {
                quality: 85.0,
                method: 4,
            },
            resize_filter: AnimatedWebpResizeFilter::Bilinear,
            use_sharp_yuv: true,
            autofilter: false,
            filter_strength: 20,
            filter_sharpness: 0,
            filter_type: 1,
            alpha_quality: 100,
            // Preprocessing mode 2 uses dithering. It is deliberately off to
            // avoid frame-to-frame noise in animated content.
            preprocessing: 0,
            allow_mixed: false,
            thread_level: false,
            keyframe_policy: AnimatedWebpKeyframePolicy::Bounded,
            kmin: 3,
            kmax: 5,
            output_policy: AnimatedWebpOutputPolicy::AlwaysUseEncoded,
            max_input_bytes: 256 * 1024 * 1024,
            max_canvas_pixels: 100_000_000,
            max_frame_count: 10_000,
            max_total_duration_ms: 60 * 60 * 1000,
            max_frame_rgba_bytes: 400 * 1024 * 1024,
            max_output_rgba_bytes: 400 * 1024 * 1024,
        }
    }
}

/// Size preset
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "clap", derive(clap::ValueEnum))]
pub enum SizePreset {
    /// 1920×1080
    FullHd,
    /// 1280×720
    Hd,
    /// 3840×2160
    FourK,
    /// 2732×2048
    IpadPro,
    /// 2360×1640
    IpadAir,
    /// 2048×1536
    Ipad,
    /// 1264×1680
    Kindle,
    /// Use --max-width / --max-height values
    Custom,
}

impl SizePreset {
    pub fn dimensions(&self) -> Option<(u32, u32)> {
        match self {
            Self::FullHd => Some((1920, 1080)),
            Self::Hd => Some((1280, 720)),
            Self::FourK => Some((3840, 2160)),
            Self::IpadPro => Some((2732, 2048)),
            Self::IpadAir => Some((2360, 1640)),
            Self::Ipad => Some((2048, 1536)),
            Self::Kindle => Some((1264, 1680)),
            Self::Custom => None,
        }
    }

    /// Return preset dimensions, or fall back to the given values
    pub fn effective_dimensions(&self, max_width: u32, max_height: u32) -> (u32, u32) {
        self.dimensions().unwrap_or((max_width, max_height))
    }
}

/// Processing configuration
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct OptimizeConfig {
    /// Size preset (Custom uses max_width / max_height)
    pub preset: SizePreset,
    /// Maximum width after resizing (px) — used only when preset is Custom
    pub max_width: u32,
    /// Maximum height after resizing (px) — used only when preset is Custom
    pub max_height: u32,
    /// JPEG quality (1-100) — used when output format is JPEG, or when output format
    /// is Original and convert_only is false (JPEG inputs may be re-encoded)
    pub jpeg_quality: u8,
    /// Output directory (None = same as input)
    pub output_dir: Option<std::path::PathBuf>,
    /// Output filename suffix (e.g. "_new")
    pub output_suffix: String,
    /// Number of threads (0 = auto = half of logical CPUs, minimum 1)
    pub threads: usize,
    /// Output image format
    pub output_format: OutputFormat,
    /// Convert format only — skip resize entirely.
    /// If input and output formats match, bytes are passed through without re-encoding.
    pub convert_only: bool,
    /// Resampling filter used for static images that need resizing.
    #[serde(default)]
    pub resize_filter: ResizeFilter,
    /// Dedicated settings for animated WebP entries and animated GIF input.
    /// Animated WebP remains WebP and animated GIF input is converted to WebP;
    /// animated GIF `convert_only` selects a no-op resize plan only.
    #[serde(default)]
    pub animated_webp: AnimatedWebpOptions,
    /// Log output mode
    pub log_mode: LogMode,
    /// Output file conflict resolution
    pub overwrite_mode: OverwriteMode,
}

impl OptimizeConfig {
    /// Return effective (width, height) from preset or max_width/max_height
    pub fn effective_dimensions(&self) -> (u32, u32) {
        self.preset
            .dimensions()
            .unwrap_or((self.max_width, self.max_height))
    }
}

impl Default for OptimizeConfig {
    fn default() -> Self {
        Self {
            preset: SizePreset::Ipad,
            max_width: 2048,
            max_height: 1536,
            jpeg_quality: 85,
            output_dir: None,
            output_suffix: "_new".to_string(),
            threads: 0,
            output_format: OutputFormat::Jpeg,
            convert_only: false,
            resize_filter: ResizeFilter::default(),
            animated_webp: AnimatedWebpOptions::default(),
            log_mode: LogMode::Cli,
            overwrite_mode: OverwriteMode::Skip,
        }
    }
}

/// Format byte size as human-readable string (e.g. "12.3 MB")
pub fn format_size(bytes: u64) -> String {
    const GIB: u64 = 1024 * 1024 * 1024;
    const MIB: u64 = 1024 * 1024;
    const KIB: u64 = 1024;
    if bytes >= GIB {
        format!("{:.1} GB", bytes as f64 / GIB as f64)
    } else if bytes >= MIB {
        format!("{:.1} MB", bytes as f64 / MIB as f64)
    } else if bytes >= KIB {
        format!("{:.1} KB", bytes as f64 / KIB as f64)
    } else {
        format!("{} B", bytes)
    }
}

/// Format elapsed seconds as e.g. "2m14s"
pub fn format_elapsed(secs: u64) -> String {
    if secs >= 3600 {
        format!(
            "{}h{:02}m{:02}s",
            secs / 3600,
            (secs % 3600) / 60,
            secs % 60
        )
    } else if secs >= 60 {
        format!("{}m{:02}s", secs / 60, secs % 60)
    } else {
        format!("{}s", secs)
    }
}

/// Progress events (used by both CLI stdout and GUI channel)
#[derive(Debug, Clone, serde::Serialize)]
#[serde(tag = "type")]
pub enum ProgressEvent {
    /// ZIP processing started
    ZipStarted { path: String, image_count: usize },
    /// One image resized
    ImageDone {
        zip_path: String,
        image_index: usize,
        total: usize,
    },
    /// ZIP processing done
    ZipDone {
        path: String,
        output_path: String,
        input_bytes: u64,
        output_bytes: u64,
        static_webp_dimension_limit_retained: usize,
    },
    /// ZIP skipped by archive/output policy
    ZipSkipped { path: String, reason: String },
    /// ZIP processing error
    ZipError { path: String, message: String },
    /// All done
    AllDone {
        total_zips: usize,
        succeeded: usize,
        skipped: usize,
        failed: usize,
        total_input_bytes: u64,
        total_output_bytes: u64,
        static_webp_dimension_limit_retained: usize,
    },
}
