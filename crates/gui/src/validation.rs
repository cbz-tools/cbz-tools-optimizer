use crate::{config::OptProfile, profile::ProfileSettings};
use std::path::Path;

pub fn display_path(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

pub fn validate_profile(profile: &OptProfile) -> Result<(), Vec<String>> {
    let mut errors = Vec::new();
    if profile.display_name.trim().is_empty() {
        errors.push("Enter a profile name.".into());
    }
    if let Err(error) = validate_settings(&profile.settings) {
        errors.push(error);
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

pub fn validate_settings(s: &ProfileSettings) -> Result<(), String> {
    if s.output_format == "jxl" && !s.convert_only {
        return Err("JPEG XL output requires Convert Only.".into());
    }
    if s.threads > 256 {
        return Err("Threads must be between 0 and 256.".into());
    }
    if s.max_width > 65535 || s.max_height > 65535 {
        return Err("Width and height must not exceed 65535 pixels.".into());
    }
    if !(1..=100).contains(&s.jpeg_quality) {
        return Err("Quality must be between 1 and 100.".into());
    }
    if !s.convert_only && s.preset == "custom" && (s.max_width == 0 || s.max_height == 0) {
        return Err("Custom width and height must be positive.".into());
    }
    if s.animated_webp_keyframes == "bounded"
        && (s.animated_webp_kmin > 65535 || s.animated_webp_kmax > 65535)
    {
        return Err("Keyframe intervals must not exceed 65535.".into());
    }
    if s.animated_webp_keyframes == "bounded"
        && !(s.animated_webp_kmin >= 0
            && s.animated_webp_kmax >= 2
            && s.animated_webp_kmin < s.animated_webp_kmax
            && s.animated_webp_kmin > s.animated_webp_kmax / 2)
    {
        return Err("Keyframes require kmax >= 2 and kmax/2 < kmin < kmax.".into());
    }
    if s.suffix
        .contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|'])
    {
        return Err("Output suffix contains an invalid filename character.".into());
    }
    if !s.output_dir.is_empty() && !Path::new(&s.output_dir).is_dir() {
        return Err("Output directory must exist.".into());
    }
    Ok(())
}
