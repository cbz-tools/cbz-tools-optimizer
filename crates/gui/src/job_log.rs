use chrono::Local;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum FileStatus {
    #[default]
    Pending,
    Running,
    Completed,
    Skipped,
    Error,
    Cancelled,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileJobLog {
    pub file_id: Uuid,
    pub file_name: String,
    pub path: String,
    pub status: FileStatus,
    pub started_at: Option<String>,
    pub finished_at: Option<String>,
    pub duration_ms: Option<u128>,
    pub error: Option<String>,
    pub detail: Option<String>,
    pub output_path: Option<String>,
    pub input_bytes: Option<u64>,
    pub output_bytes: Option<u64>,
}

impl FileJobLog {
    pub fn pending(file_id: Uuid, file_name: String, path: String) -> Self {
        Self {
            file_id,
            file_name,
            path,
            status: FileStatus::Pending,
            started_at: None,
            finished_at: None,
            duration_ms: None,
            error: None,
            detail: None,
            output_path: None,
            input_bytes: None,
            output_bytes: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JobLog {
    pub job_id: Uuid,
    pub tab_id: Uuid,
    pub tab_name: String,
    pub started_at: String,
    pub finished_at: Option<String>,
    #[serde(default)]
    pub duration_ms: Option<u128>,
    pub aborted: bool,
    #[serde(default)]
    pub stop_reason: Option<String>,
    #[serde(with = "shared_files")]
    pub files: Vec<Arc<FileJobLog>>,
}

#[derive(Default, Clone, Copy)]
pub struct JobResultCounts {
    completed: usize,
    skipped: usize,
    errors: usize,
    cancelled: usize,
}
impl JobResultCounts {
    pub fn from_statuses(files: impl IntoIterator<Item = FileStatus>) -> Self {
        let mut counts = Self::default();
        for status in files {
            match status {
                FileStatus::Completed => counts.completed += 1,
                FileStatus::Skipped => counts.skipped += 1,
                FileStatus::Error => counts.errors += 1,
                FileStatus::Cancelled => counts.cancelled += 1,
                _ => {}
            }
        }
        counts
    }
    pub fn display_parts(&self) -> Vec<String> {
        [
            ("Comp", self.completed),
            ("Skip", self.skipped),
            ("Err", self.errors),
            ("Cancel", self.cancelled),
        ]
        .into_iter()
        .filter(|(_, count)| *count > 0)
        .map(|(label, count)| format!("{label}: {count}"))
        .collect()
    }
}

pub fn timestamp_now() -> String {
    Local::now().format("%Y-%m-%d %H:%M:%S %:z").to_string()
}

// Arc ownership is internal only; JSON remains an ordinary array of file records.
mod shared_files {
    use super::*;
    use serde::{Deserializer, Serializer};
    pub fn serialize<S: Serializer>(
        files: &[Arc<FileJobLog>],
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(files.iter().map(AsRef::as_ref))
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Vec<Arc<FileJobLog>>, D::Error> {
        Vec::<FileJobLog>::deserialize(deserializer)
            .map(|files| files.into_iter().map(Arc::new).collect())
    }
}
