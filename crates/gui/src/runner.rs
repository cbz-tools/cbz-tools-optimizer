use crate::{
    config::OptProfile,
    job_log::{FileJobLog, FileStatus, timestamp_now},
};
use cbz_tools_optimizer_core::{ProgressEvent, processor::process_archives_gui};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc::SyncSender,
    },
    time::Instant,
};
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct RunnerFile {
    pub id: Uuid,
    pub path: PathBuf,
}

pub struct JobSnapshot {
    pub profile: OptProfile,
    pub files: Vec<RunnerFile>,
}

#[derive(Debug, Clone, Copy)]
pub struct JobTotals {
    pub input_bytes: u64,
    pub output_bytes: u64,
}

#[derive(Debug)]
pub enum RunnerEvent {
    FileStarted {
        entry: FileJobLog,
    },
    FileFinished {
        entry: FileJobLog,
        progress: Option<(usize, usize)>,
    },
    Finished {
        aborted: bool,
        finished_at: String,
        stop_reason: Option<String>,
        totals: Option<JobTotals>,
        static_webp_dimension_limit_retained: usize,
    },
}

pub fn pending_log_entry(file_id: Uuid, input: &Path) -> FileJobLog {
    FileJobLog::pending(
        file_id,
        input
            .file_name()
            .unwrap_or(input.as_os_str())
            .to_string_lossy()
            .into_owned(),
        input.to_string_lossy().into_owned(),
    )
}

/// One job-local slot per archive. Images never enter the lifecycle queue.
#[derive(Default)]
pub struct ProgressSlot {
    done: usize,
    total: usize,
    dirty: bool,
}

pub struct ProgressState {
    slots: HashMap<String, Mutex<ProgressSlot>>,
    dirty_paths: Mutex<Vec<String>>,
}
pub type SharedProgress = Arc<ProgressState>;

pub fn progress_slots(files: &[RunnerFile]) -> SharedProgress {
    Arc::new(ProgressState {
        slots: files
            .iter()
            .map(|file| {
                (
                    file.path.to_string_lossy().into_owned(),
                    Mutex::new(ProgressSlot::default()),
                )
            })
            .collect(),
        dirty_paths: Mutex::new(Vec::new()),
    })
}

pub fn take_progress(progress: &SharedProgress) -> Vec<(String, usize, usize)> {
    // Release the dirty-list lock before taking any slot locks. Each archive
    // appears at most once between drains, independent of its image count.
    let paths = std::mem::take(&mut *progress.dirty_paths.lock().expect("dirty progress lock"));
    paths
        .into_iter()
        .filter_map(|path| {
            let mut slot = progress
                .slots
                .get(&path)?
                .lock()
                .expect("progress slot lock");
            if !std::mem::take(&mut slot.dirty) {
                return None;
            }
            Some((path, slot.done, slot.total))
        })
        .collect()
}

fn final_progress(progress: &SharedProgress, path: &str) -> Option<(usize, usize)> {
    let slot = progress
        .slots
        .get(path)?
        .lock()
        .expect("progress slot lock");
    // Keep the dirty marker until the GUI drains its entry; no duplicate dirty
    // entry can be enqueued while a terminal event waits for channel capacity.
    (slot.done > 0).then_some((slot.done, slot.total))
}

pub fn run_job(
    snapshot: JobSnapshot,
    stop: Arc<AtomicBool>,
    tx: SyncSender<RunnerEvent>,
    progress: SharedProgress,
) {
    let paths: Vec<_> = snapshot
        .files
        .iter()
        .map(|file| file.path.clone())
        .collect();
    let entries: Mutex<HashMap<String, (FileJobLog, Option<Instant>)>> = Mutex::new(
        snapshot
            .files
            .iter()
            .map(|file| {
                (
                    file.path.to_string_lossy().into_owned(),
                    (pending_log_entry(file.id, &file.path), None),
                )
            })
            .collect(),
    );
    let retained_due_to_static_webp_dimension_limit = AtomicUsize::new(0);
    // A single Core invocation preserves archive parallelism, thread budgets,
    // output planning and global memory limits across the entire GUI job.
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        process_archives_gui(
            &paths,
            &snapshot.profile.settings.optimize_config(),
            Arc::clone(&stop),
            |event| {
                if let ProgressEvent::ImageDone {
                    zip_path, total, ..
                } = &event
                {
                    if let Some(slot) = progress.slots.get(zip_path) {
                        let mut slot = slot.lock().expect("progress slot lock");
                        slot.done += 1;
                        slot.total = *total;
                        if !slot.dirty {
                            slot.dirty = true;
                            progress
                                .dirty_paths
                                .lock()
                                .expect("dirty progress lock")
                                .push(zip_path.clone());
                        }
                    }
                    return;
                }
                if let ProgressEvent::AllDone {
                    static_webp_dimension_limit_retained,
                    ..
                } = &event
                {
                    retained_due_to_static_webp_dimension_limit
                        .store(*static_webp_dimension_limit_retained, Ordering::Relaxed);
                    return;
                }
                let path = match &event {
                    ProgressEvent::ZipStarted { path, .. }
                    | ProgressEvent::ZipDone { path, .. }
                    | ProgressEvent::ZipSkipped { path, .. }
                    | ProgressEvent::ZipError { path, .. } => path,
                    _ => return,
                };
                let mut entries = entries.lock().expect("job entries lock");
                let Some((entry, started)) = entries.get_mut(path) else {
                    return;
                };
                match event {
                    ProgressEvent::ZipStarted { .. } => {
                        entry.status = FileStatus::Running;
                        entry.started_at = Some(timestamp_now());
                        *started = Some(Instant::now());
                        let _ = tx.send(RunnerEvent::FileStarted {
                            entry: entry.clone(),
                        });
                        return;
                    }
                    ProgressEvent::ZipDone {
                        output_path,
                        input_bytes,
                        output_bytes,
                        ..
                    } => {
                        entry.status = FileStatus::Completed;
                        entry.output_path = Some(output_path);
                        entry.input_bytes = Some(input_bytes);
                        entry.output_bytes = Some(output_bytes);
                    }
                    ProgressEvent::ZipSkipped { reason, .. } => {
                        entry.status = FileStatus::Skipped;
                        entry.detail = Some(reason);
                    }
                    ProgressEvent::ZipError { message, .. } => {
                        entry.status = FileStatus::Error;
                        entry.error = Some(message);
                    }
                    _ => return,
                }
                entry.finished_at = Some(timestamp_now());
                entry.duration_ms = started.map(|time| time.elapsed().as_millis());
                let final_progress = final_progress(&progress, &entry.path);
                let _ = tx.send(RunnerEvent::FileFinished {
                    progress: final_progress,
                    entry: entry.clone(),
                });
            },
        )
    }));
    let (aborted, reason) = match result {
        Ok(result) if !result.cancelled.is_empty() => (true, Some("Cancelled by user.".to_owned())),
        Ok(_) => (false, None),
        Err(_) => (true, Some("Optimization worker panicked.".to_owned())),
    };
    // Core returns after joining every worker and cleaning owned temporary files.
    // Every uncompleted entry, including work not yet started, gets a terminal state.
    for (entry, started) in entries.lock().expect("job entries lock").values_mut() {
        if matches!(entry.status, FileStatus::Pending | FileStatus::Running) {
            entry.status = if stop.load(Ordering::Acquire) {
                FileStatus::Cancelled
            } else {
                FileStatus::Error
            };
            entry.error = reason.clone();
            entry.finished_at = Some(timestamp_now());
            entry.duration_ms = started.map(|time| time.elapsed().as_millis());
            let final_progress = final_progress(&progress, &entry.path);
            let _ = tx.send(RunnerEvent::FileFinished {
                progress: final_progress,
                entry: entry.clone(),
            });
        }
    }
    // Sum only comparable successful files, including successes in partial jobs.
    let totals = entries
        .lock()
        .expect("job entries lock")
        .values()
        .filter(|(entry, _)| entry.status == FileStatus::Completed)
        .filter_map(|(entry, _)| Some((entry.input_bytes?, entry.output_bytes?)))
        .fold(None, |totals: Option<JobTotals>, (input, output)| {
            let previous = totals.unwrap_or(JobTotals {
                input_bytes: 0,
                output_bytes: 0,
            });
            Some(JobTotals {
                input_bytes: previous.input_bytes.saturating_add(input),
                output_bytes: previous.output_bytes.saturating_add(output),
            })
        });
    let _ = tx.send(RunnerEvent::Finished {
        aborted,
        finished_at: timestamp_now(),
        stop_reason: reason,
        totals,
        static_webp_dimension_limit_retained: retained_due_to_static_webp_dimension_limit
            .load(Ordering::Relaxed),
    });
}
