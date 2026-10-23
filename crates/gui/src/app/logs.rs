use super::*;

impl OptimizerApp {
    pub(super) fn finalize_log(
        &mut self,
        tab_id: Uuid,
        aborted: bool,
        finished_at: String,
        stop_reason: Option<String>,
        duration: Duration,
    ) {
        if let Some(log) = self.latest_log_mut(tab_id) {
            for file in &mut log.files {
                if matches!(file.status, FileStatus::Pending | FileStatus::Running) {
                    let file = Arc::make_mut(file);
                    file.status = FileStatus::Error;
                    file.error.clone_from(&stop_reason);
                    file.finished_at = Some(finished_at.clone());
                }
            }
            log.aborted = aborted;
            log.stop_reason = stop_reason;
            log.finished_at = Some(finished_at);
            log.duration_ms = Some(duration.as_millis());
        }
    }

    pub(super) fn drain_closing_events(&mut self) {
        let events: Vec<_> = self
            .receiver
            .as_ref()
            .map(|receiver| {
                receiver
                    .lock()
                    .expect("runner receiver lock")
                    .try_iter()
                    .take(256)
                    .collect()
            })
            .unwrap_or_default();
        let Some((tab_id, duration)) = self
            .active_job
            .as_ref()
            .map(|job| (job.tab_id, job.started.elapsed()))
        else {
            return;
        };
        for event in events {
            match event {
                RunnerEvent::FileStarted { entry } | RunnerEvent::FileFinished { entry, .. } => {
                    self.update_job_file_entry(tab_id, entry);
                }
                RunnerEvent::Finished {
                    aborted,
                    finished_at,
                    stop_reason,
                    ..
                } => {
                    self.finalize_log(tab_id, aborted, finished_at, stop_reason, duration);
                }
            }
        }
    }

    pub(super) fn latest_log(&self, tab_id: Uuid) -> Option<&JobLog> {
        self.histories.get(&tab_id)?.first().map(AsRef::as_ref)
    }

    pub(super) fn latest_log_mut(&mut self, tab_id: Uuid) -> Option<&mut JobLog> {
        self.histories
            .get_mut(&tab_id)?
            .first_mut()
            .map(Arc::make_mut)
    }

    pub(super) fn update_job_file_entry(&mut self, tab_id: Uuid, entry: FileJobLog) {
        let Some(&index) = self
            .log_indices
            .get(&tab_id)
            .and_then(|indices| indices.get(&entry.file_id))
        else {
            return;
        };
        let entry = Arc::new(entry);
        if let Some(log) = self.latest_log_mut(tab_id)
            && let Some(target) = log
                .files
                .get_mut(index)
                .filter(|file| file.file_id == entry.file_id)
        {
            *target = Arc::clone(&entry);
            let total = log.files.len();
            self.file_logs
                .insert((tab_id, entry.file_id), (entry, index + 1, total));
        }
    }

    pub(super) fn save_job_log(&mut self, tab_id: Uuid, final_save: bool) {
        if let Some(history) = self.histories.get(&tab_id) {
            let export = final_save
                && self
                    .tabs
                    .iter()
                    .find(|tab| tab.profile.id == tab_id)
                    .is_some_and(|tab| {
                        matches!(tab.profile.settings.log_mode.as_str(), "both" | "file")
                    });
            self.log_writer
                .save(tab_id, history.clone(), export, final_save);
            self.last_log_save = Instant::now();
            self.log_dirty = false;
        }
    }

    pub(super) fn format_file_log(&self, tab_id: Uuid, file_id: Uuid) -> Option<String> {
        if let Some(log) = self.latest_log(tab_id)
            && let Some(&index) = self
                .log_indices
                .get(&tab_id)
                .and_then(|indices| indices.get(&file_id))
            && let Some(entry) = log
                .files
                .get(index)
                .filter(|entry| entry.file_id == file_id)
        {
            return Some(format_log_entry(entry, index + 1, log.files.len()));
        }
        let (entry, index, total) = self.file_logs.get(&(tab_id, file_id))?;
        Some(format_log_entry(entry, *index, *total))
    }

    pub(super) fn has_file_log(&self, tab_id: Uuid, file_id: Uuid) -> bool {
        self.file_logs.contains_key(&(tab_id, file_id))
            || self
                .log_indices
                .get(&tab_id)
                .is_some_and(|indices| indices.contains_key(&file_id))
    }

    pub(super) fn format_job_log(&self, tab_id: Uuid) -> Option<String> {
        let log = if let Some(id) = self.history_job_id {
            self.histories
                .get(&tab_id)?
                .iter()
                .find(|log| log.job_id == id)?
                .as_ref()
        } else {
            self.latest_log(tab_id)?
        };
        let mut text = format!(
            "Job Log\nTab: {}\nStarted: {}\nFiles: {}\nJob ID: {}\n\n",
            log.tab_name,
            log.started_at,
            log.files.len(),
            log.job_id
        );
        for (index, entry) in log.files.iter().enumerate() {
            text.push_str(&format_log_entry(entry, index + 1, log.files.len()));
            text.push('\n');
        }
        if let Some(finished) = &log.finished_at {
            text.push_str(&format!("Finished: {finished}\n"));
        }
        if let Some(duration) = log.duration_ms {
            text.push_str(&format!("Duration: {:.1}s\n", duration as f64 / 1000.0));
        }
        if log.aborted {
            text.push_str(log.stop_reason.as_deref().unwrap_or("Job stopped."));
            text.push('\n');
        }
        Some(text)
    }
}
