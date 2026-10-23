use std::{
    env, fs,
    fs::OpenOptions,
    io::Write,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub const CURRENT_SCHEMA_VERSION: u32 = 1;
pub const DEFAULT_THEME_NAME: &str = "Default Light";
fn default_language() -> String {
    "en".into()
}

#[derive(Debug, Deserialize)]
struct LegacyAppConfig {
    lang: String,
    preset: String,
    max_width: u32,
    max_height: u32,
    jpeg_quality: u8,
    output_format: String,
    convert_only: bool,
    #[serde(default = "legacy_default_resize_filter")]
    resize_filter: String,
    #[serde(default = "legacy_default_animated_webp_filter")]
    animated_webp_filter: String,
    #[serde(default = "legacy_default_animated_webp_keyframes")]
    animated_webp_keyframes: String,
    #[serde(default = "legacy_default_animated_webp_kmin")]
    animated_webp_kmin: i32,
    #[serde(default = "legacy_default_animated_webp_kmax")]
    animated_webp_kmax: i32,
    #[serde(default = "legacy_default_animated_webp_output_policy")]
    animated_webp_output_policy: String,
    suffix: String,
    output_dir: String,
    threads: usize,
    overwrite_mode: String,
    log_mode: String,
    window_x: Option<i32>,
    window_y: Option<i32>,
}

fn legacy_default_resize_filter() -> String {
    "catmull-rom".into()
}

fn legacy_default_animated_webp_filter() -> String {
    "bilinear".into()
}

fn legacy_default_animated_webp_keyframes() -> String {
    "bounded".into()
}

fn legacy_default_animated_webp_kmin() -> i32 {
    3
}

fn legacy_default_animated_webp_kmax() -> i32 {
    5
}

fn legacy_default_animated_webp_output_policy() -> String {
    "always-use-encoded".into()
}

impl LegacyAppConfig {
    fn into_current(self) -> AppConfig {
        let settings = crate::profile::ProfileSettings {
            preset: self.preset,
            max_width: self.max_width,
            max_height: self.max_height,
            jpeg_quality: self.jpeg_quality,
            output_format: self.output_format,
            convert_only: self.convert_only,
            resize_filter: self.resize_filter,
            animated_webp_filter: self.animated_webp_filter,
            animated_webp_keyframes: self.animated_webp_keyframes,
            animated_webp_kmin: self.animated_webp_kmin,
            animated_webp_kmax: self.animated_webp_kmax,
            animated_webp_output_policy: self.animated_webp_output_policy,
            suffix: self.suffix,
            output_dir: self.output_dir,
            threads: self.threads,
            overwrite_mode: self.overwrite_mode,
            log_mode: self.log_mode,
        };
        let profile = OptProfile {
            settings,
            ..OptProfile::new(1)
        };
        let selected_tab_id = Some(profile.id);
        AppConfig {
            lang: self.lang,
            tabs: vec![profile],
            selected_tab_id,
            window_x: self.window_x.map(|value| value as f32),
            window_y: self.window_y.map(|value| value as f32),
            ..AppConfig::default()
        }
    }
}

static TEMP_FILE_COUNTER: AtomicU64 = AtomicU64::new(0);

fn default_theme_name() -> String {
    DEFAULT_THEME_NAME.to_owned()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OptProfile {
    pub id: Uuid,
    pub display_name: String,
    #[serde(default)]
    pub settings: crate::profile::ProfileSettings,
    #[serde(default)]
    pub keep_job_log_history: bool,
}

impl OptProfile {
    pub fn new(index: usize) -> Self {
        Self {
            id: Uuid::new_v4(),
            display_name: format!("Optimize {index}"),
            settings: Default::default(),
            keep_job_log_history: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    #[serde(default)]
    pub schema_version: u32,
    #[serde(default = "default_theme_name")]
    pub theme: String,
    #[serde(default = "default_language")]
    pub lang: String,
    pub tabs: Vec<OptProfile>,
    pub selected_tab_id: Option<Uuid>,
    pub window_x: Option<f32>,
    pub window_y: Option<f32>,
    #[serde(default)]
    pub window_width: Option<f32>,
    #[serde(default)]
    pub window_height: Option<f32>,
}

impl Default for AppConfig {
    fn default() -> Self {
        let first = OptProfile::new(1);
        Self {
            schema_version: CURRENT_SCHEMA_VERSION,
            theme: default_theme_name(),
            lang: default_language(),
            selected_tab_id: Some(first.id),
            tabs: vec![first],
            window_x: None,
            window_y: None,
            window_width: None,
            window_height: None,
        }
    }
}

impl AppConfig {
    pub fn normalize(&mut self) {
        if self.tabs.is_empty() {
            self.selected_tab_id = None;
            return;
        }
        if !self
            .selected_tab_id
            .is_some_and(|selected| self.tabs.iter().any(|tab| tab.id == selected))
        {
            self.selected_tab_id = self.tabs.first().map(|tab| tab.id);
        }
    }
}

fn executable_directory() -> PathBuf {
    env::current_exe()
        .ok()
        .and_then(|path| path.parent().map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from("."))
}

fn config_directory() -> PathBuf {
    env::var_os("CBZ_OPT_GUI_CONFIG_DIR")
        .map(PathBuf::from)
        .filter(|path| path.is_dir())
        .unwrap_or_else(executable_directory)
}

pub fn log_data_directory() -> PathBuf {
    if let Some(directory) = env::var_os("CBZ_OPT_GUI_CONFIG_DIR")
        .map(PathBuf::from)
        .filter(|path| path.is_dir())
    {
        return directory;
    }

    env::var_os("APPDATA")
        .map(PathBuf::from)
        .filter(|path| path.is_dir())
        .or_else(|| {
            env::var_os("LOCALAPPDATA")
                .map(PathBuf::from)
                .filter(|path| path.is_dir())
        })
        .map(|directory| directory.join("cbz-tools-optimizer"))
        .unwrap_or_else(executable_directory)
}

pub fn config_path() -> PathBuf {
    config_directory().join("cbz-opt-gui.toml")
}

pub fn load() -> (AppConfig, Option<String>, bool) {
    let path = config_path();
    match fs::read_to_string(&path) {
        Ok(contents) => {
            let parsed_value = match toml::from_str::<toml::Value>(&contents) {
                Ok(value) => value,
                Err(error) => {
                    return (
                        AppConfig::default(),
                        Some(format!(
                            "Could not read {}: {error}. Configuration saving is disabled to protect this file.",
                            path.display()
                        )),
                        false,
                    );
                }
            };
            let schema_version = match parsed_value.get("schema_version") {
                None => 0,
                Some(value) => match value
                    .as_integer()
                    .and_then(|version| u32::try_from(version).ok())
                {
                    Some(version) => version,
                    None => {
                        return (
                            AppConfig::default(),
                            Some(format!(
                                "Invalid configuration schema_version {} in {}. Configuration saving is disabled to protect this file.",
                                value,
                                path.display()
                            )),
                            false,
                        );
                    }
                },
            };
            if schema_version == CURRENT_SCHEMA_VERSION {
                match toml::from_str::<AppConfig>(&contents) {
                    Ok(mut config) => {
                        config.schema_version = CURRENT_SCHEMA_VERSION;
                        config.normalize();
                        (config, None, true)
                    }
                    Err(error) => (
                        AppConfig::default(),
                        Some(format!(
                            "Could not read {}: {error}. Configuration saving is disabled to protect this file.",
                            path.display()
                        )),
                        false,
                    ),
                }
            } else if parsed_value.get("schema_version").is_some() {
                (
                    AppConfig::default(),
                    Some(format!(
                        "Unsupported configuration schema version {} in {}. Configuration saving is disabled to protect this file.",
                        schema_version,
                        path.display()
                    )),
                    false,
                )
            } else if ["tabs", "selected_tab_id"]
                .iter()
                .any(|field| parsed_value.get(*field).is_some())
            {
                (
                    AppConfig::default(),
                    Some(format!(
                        "Tabbed configuration is missing schema_version in {}. Configuration saving is disabled to protect this file.",
                        path.display()
                    )),
                    false,
                )
            } else {
                match toml::from_str::<LegacyAppConfig>(&contents) {
                    Ok(legacy) => {
                        let config = legacy.into_current();
                        match save(&config) {
                            Ok(()) => (config, None, true),
                            Err(error) => (
                                config,
                                Some(format!(
                                    "Could not migrate {}: {error}. The original configuration was preserved and saving is disabled.",
                                    path.display()
                                )),
                                false,
                            ),
                        }
                    }
                    Err(error) => (
                        AppConfig::default(),
                        Some(format!(
                            "Could not read legacy configuration {}: {error}. Configuration saving is disabled to protect this file.",
                            path.display()
                        )),
                        false,
                    ),
                }
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            (AppConfig::default(), None, true)
        }
        Err(error) => (
            AppConfig::default(),
            Some(format!(
                "Could not read {}: {error}. Configuration saving is disabled to protect this file.",
                path.display()
            )),
            false,
        ),
    }
}

pub fn save(config: &AppConfig) -> Result<(), String> {
    let path = config_path();
    let parent = path
        .parent()
        .ok_or_else(|| "Configuration path has no parent folder".to_owned())?;
    fs::create_dir_all(parent)
        .map_err(|error| format!("Could not create {}: {error}", parent.display()))?;
    let mut config = config.clone();
    config.schema_version = CURRENT_SCHEMA_VERSION;
    let contents = toml::to_string_pretty(&config)
        .map_err(|error| format!("Could not serialize configuration: {error}"))?;
    let (temporary_path, mut temporary_file) = create_temporary_file(&path)?;
    let write_result = temporary_file
        .write_all(contents.as_bytes())
        .and_then(|()| temporary_file.sync_all());
    drop(temporary_file);
    if let Err(error) = write_result {
        let _ = fs::remove_file(&temporary_path);
        return Err(format!("Could not save {}: {error}", path.display()));
    }

    if let Err(error) = replace_file(&temporary_path, &path) {
        let _ = fs::remove_file(&temporary_path);
        return Err(format!("Could not save {}: {error}", path.display()));
    }
    Ok(())
}

fn create_temporary_file(path: &std::path::Path) -> Result<(PathBuf, fs::File), String> {
    let parent = path
        .parent()
        .ok_or_else(|| "Configuration path has no parent folder".to_owned())?;
    let file_name = path
        .file_name()
        .ok_or_else(|| "Configuration path has no file name".to_owned())?;

    for _ in 0..100 {
        let sequence = TEMP_FILE_COUNTER.fetch_add(1, Ordering::Relaxed);
        let mut temporary_name = file_name.to_os_string();
        temporary_name.push(format!(".{}.{}.tmp", std::process::id(), sequence));
        let temporary_path = parent.join(temporary_name);
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary_path)
        {
            Ok(file) => return Ok((temporary_path, file)),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => {
                return Err(format!(
                    "Could not create temporary configuration file {}: {error}",
                    temporary_path.display()
                ));
            }
        }
    }
    Err("Could not allocate a temporary configuration file".to_owned())
}

#[cfg(windows)]
pub(crate) fn replace_file(
    source: &std::path::Path,
    destination: &std::path::Path,
) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;

    const MOVEFILE_REPLACE_EXISTING: u32 = 0x1;
    const MOVEFILE_WRITE_THROUGH: u32 = 0x8;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn MoveFileExW(
            existing_file_name: *const u16,
            new_file_name: *const u16,
            flags: u32,
        ) -> i32;
    }

    let source: Vec<u16> = source.as_os_str().encode_wide().chain(Some(0)).collect();
    let destination: Vec<u16> = destination
        .as_os_str()
        .encode_wide()
        .chain(Some(0))
        .collect();
    let result = unsafe {
        MoveFileExW(
            source.as_ptr(),
            destination.as_ptr(),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
    };
    if result == 0 {
        Err(std::io::Error::last_os_error())
    } else {
        Ok(())
    }
}

#[cfg(not(windows))]
pub(crate) fn replace_file(
    source: &std::path::Path,
    destination: &std::path::Path,
) -> std::io::Result<()> {
    fs::rename(source, destination)
}
