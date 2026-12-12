use cbz_tools_optimizer_core::*;
use std::path::PathBuf;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct ProfileSettings {
    pub preset: String,
    pub max_width: u32,
    pub max_height: u32,
    pub jpeg_quality: u8,
    pub output_format: String,
    pub convert_only: bool,
    #[serde(default = "default_resize_filter")]
    pub resize_filter: String,
    #[serde(default = "default_animated_webp_filter")]
    pub animated_webp_filter: String,
    #[serde(default = "default_animated_webp_keyframes")]
    pub animated_webp_keyframes: String,
    #[serde(default = "default_animated_webp_kmin")]
    pub animated_webp_kmin: i32,
    #[serde(default = "default_animated_webp_kmax")]
    pub animated_webp_kmax: i32,
    #[serde(default = "default_animated_webp_output_policy")]
    pub animated_webp_output_policy: String,
    pub suffix: String,
    pub output_dir: String,
    pub threads: usize,
    pub overwrite_mode: String,
    pub log_mode: String,
}

impl Default for ProfileSettings {
    fn default() -> Self {
        Self {
            preset: "ipad".into(),
            max_width: 2048,
            max_height: 1536,
            jpeg_quality: 85,
            output_format: "jpeg".into(),
            convert_only: false,
            resize_filter: default_resize_filter(),
            animated_webp_filter: default_animated_webp_filter(),
            animated_webp_keyframes: default_animated_webp_keyframes(),
            animated_webp_kmin: default_animated_webp_kmin(),
            animated_webp_kmax: default_animated_webp_kmax(),
            animated_webp_output_policy: default_animated_webp_output_policy(),
            suffix: "_new".into(),
            output_dir: String::new(),
            threads: 0,
            overwrite_mode: "skip".into(),
            log_mode: "cli".into(),
        }
    }
}

fn default_animated_webp_filter() -> String {
    "bilinear".into()
}

fn default_resize_filter() -> String {
    "catmull-rom".into()
}

fn default_animated_webp_keyframes() -> String {
    "bounded".into()
}

fn default_animated_webp_kmin() -> i32 {
    3
}

fn default_animated_webp_kmax() -> i32 {
    5
}

fn default_animated_webp_output_policy() -> String {
    "always-use-encoded".into()
}

fn parse_animated_webp_filter(value: &str) -> AnimatedWebpResizeFilter {
    match value {
        "catmull-rom" => AnimatedWebpResizeFilter::CatmullRom,
        "lanczos3" => AnimatedWebpResizeFilter::Lanczos3,
        _ => AnimatedWebpResizeFilter::Bilinear,
    }
}

fn parse_resize_filter(value: &str) -> ResizeFilter {
    match value {
        "bilinear" => ResizeFilter::Bilinear,
        "lanczos3" => ResizeFilter::Lanczos3,
        _ => ResizeFilter::CatmullRom,
    }
}

fn parse_animated_webp_keyframes(value: &str) -> AnimatedWebpKeyframePolicy {
    match value {
        "disabled" => AnimatedWebpKeyframePolicy::Disabled,
        _ => AnimatedWebpKeyframePolicy::Bounded,
    }
}

fn parse_animated_webp_output_policy(value: &str) -> AnimatedWebpOutputPolicy {
    match value {
        "keep-original-if-larger" => AnimatedWebpOutputPolicy::KeepOriginalIfLarger,
        _ => AnimatedWebpOutputPolicy::AlwaysUseEncoded,
    }
}

pub(crate) fn parse_size_preset(value: &str) -> SizePreset {
    match value {
        "full-hd" => SizePreset::FullHd,
        "hd" => SizePreset::Hd,
        "four-k" => SizePreset::FourK,
        "ipad-pro" => SizePreset::IpadPro,
        "ipad-air" => SizePreset::IpadAir,
        "kindle" => SizePreset::Kindle,
        "custom" => SizePreset::Custom,
        _ => SizePreset::Ipad,
    }
}

impl ProfileSettings {
    pub fn optimize_config(&self) -> OptimizeConfig {
        let preset = parse_size_preset(&self.preset);
        let output_format = match self.output_format.as_str() {
            "png" => OutputFormat::Png,
            "webp" => OutputFormat::Webp,
            "avif" => OutputFormat::Avif,
            "jxl" => OutputFormat::Jxl,
            "original" => OutputFormat::Original,
            _ => OutputFormat::Jpeg,
        };
        let convert_only = self.convert_only;
        let overwrite_mode = match self.overwrite_mode.as_str() {
            "overwrite" => OverwriteMode::Overwrite,
            "rename" => OverwriteMode::Rename,
            _ => OverwriteMode::Skip,
        };
        let log_mode = match self.log_mode.as_str() {
            "silent" => LogMode::Silent,
            "both" => LogMode::Both,
            "file" => LogMode::File,
            _ => LogMode::Cli,
        };
        OptimizeConfig {
            preset,
            max_width: self.max_width,
            max_height: self.max_height,
            jpeg_quality: self.jpeg_quality,
            output_format,
            convert_only,
            resize_filter: parse_resize_filter(&self.resize_filter),
            animated_webp: AnimatedWebpOptions {
                encoding: AnimatedWebpEncoding::Lossy {
                    quality: f32::from(self.jpeg_quality),
                    method: 4,
                },
                resize_filter: parse_animated_webp_filter(&self.animated_webp_filter),
                keyframe_policy: parse_animated_webp_keyframes(&self.animated_webp_keyframes),
                kmin: self.animated_webp_kmin,
                kmax: self.animated_webp_kmax,
                output_policy: parse_animated_webp_output_policy(&self.animated_webp_output_policy),
                ..Default::default()
            },
            output_dir: if self.output_dir.is_empty() {
                None
            } else {
                Some(PathBuf::from(&self.output_dir))
            },
            output_suffix: self.suffix.clone(),
            threads: self.threads,
            overwrite_mode,
            log_mode,
        }
    }
}
