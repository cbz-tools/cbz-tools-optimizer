use super::*;

impl OptimizerApp {
    pub(super) fn start_job(&mut self, tab_id: Uuid, target: JobTarget, cx: &mut Context<Self>) {
        if self.active_job.is_some() || self.log_writer.finalizing() {
            return;
        }
        let Some(index) = self.tabs.iter().position(|tab| tab.profile.id == tab_id) else {
            return;
        };
        let target_indices = match target {
            JobTarget::AllVisible => self.tabs[index].visible_indices(),
            JobTarget::SelectedVisible => self.tabs[index].selected_visible_indices(),
        };
        if target_indices.is_empty() {
            self.banner = Some(match target {
                JobTarget::AllVisible => "No visible files are available to run.".to_owned(),
                JobTarget::SelectedVisible => "Select at least one visible file to run.".to_owned(),
            });
            return;
        }
        let profile = self.tabs[index].profile.clone();
        if let Err(errors) = validation::validate_profile(&profile) {
            self.banner = Some(errors.join(" "));
            return;
        }
        let files: Vec<RunnerFile> = target_indices
            .into_iter()
            .map(|i| RunnerFile {
                id: self.tabs[index].files[i].id,
                path: self.tabs[index].files[i].path.clone(),
            })
            .collect();
        let entries = files
            .iter()
            .map(|file| Arc::new(runner::pending_log_entry(file.id, &file.path)))
            .collect();
        let log = JobLog {
            job_id: Uuid::new_v4(),
            tab_id,
            tab_name: profile.display_name.clone(),
            started_at: timestamp_now(),
            finished_at: None,
            duration_ms: None,
            aborted: false,
            stop_reason: None,
            files: entries,
        };
        let history_limit: usize = if profile.keep_job_log_history { 20 } else { 1 };
        self.log_indices.insert(
            tab_id,
            log.files
                .iter()
                .enumerate()
                .map(|(i, file)| (file.file_id, i))
                .collect(),
        );
        let history = self.histories.entry(tab_id).or_default();
        history.truncate(history_limit.saturating_sub(1));
        history.insert(0, Arc::new(log));
        self.save_job_log(tab_id, false);
        self.completion_summaries.remove(&tab_id);

        let target_ids: HashSet<_> = files.iter().map(|file| file.id).collect();
        for file in &mut self.tabs[index].files {
            if target_ids.contains(&file.id) {
                file.status = FileStatus::Pending;
                file.failure_detail = None;
            }
        }
        self.file_logs.retain(|(logged_tab_id, file_id), _| {
            *logged_tab_id != tab_id || !target_ids.contains(file_id)
        });

        self.tabs[index].revision += 1;
        let progress = runner::progress_slots(&files);
        let worker_progress = Arc::clone(&progress);
        let total = files.len();
        let snapshot = JobSnapshot { profile, files };
        let stop = Arc::new(AtomicBool::new(false));
        let worker_stop = Arc::clone(&stop);
        let (tx, rx) = mpsc::sync_channel(256);
        self.worker = Some(thread::spawn(move || {
            runner::run_job(snapshot, worker_stop, tx, worker_progress)
        }));
        self.receiver = Some(Arc::new(Mutex::new(rx)));
        self.active_job = Some(ActiveJob {
            tab_id,
            total,
            completed: 0,
            started: Instant::now(),
            running_progress: HashMap::new(),
            stop,
        });
        self.banner = None;

        let receiver = Arc::clone(
            self.receiver
                .as_ref()
                .expect("job receiver was just created"),
        );
        self.runner_task = Some(cx.spawn(async move |this, cx| {
            let mut elapsed_second = 0;
            loop {
                cx.background_executor().timer(POLL_INTERVAL).await;
                let progress_updates = runner::take_progress(&progress);
                let mut events = Vec::new();
                let receiver_guard = receiver.lock().expect("runner receiver lock");
                let disconnected = loop {
                    match receiver_guard.try_recv() {
                        Ok(event) => {
                            events.push(event);
                            if events.len() == 256 {
                                break false;
                            }
                        }
                        Err(mpsc::TryRecvError::Empty) => break false,
                        Err(mpsc::TryRecvError::Disconnected) => break true,
                    }
                };
                drop(receiver_guard);
                if disconnected
                    && !events
                        .iter()
                        .any(|event| matches!(event, RunnerEvent::Finished { .. }))
                {
                    events.push(RunnerEvent::Finished {
                        aborted: true,
                        finished_at: timestamp_now(),
                        stop_reason: Some("Optimization worker ended unexpectedly.".into()),
                        totals: None,
                        static_webp_dimension_limit_retained: 0,
                    });
                }
                let done = events
                    .iter()
                    .any(|event| matches!(event, RunnerEvent::Finished { .. }));
                let update = this.update(cx, |view, cx| {
                    let state_changed = !events.is_empty();
                    view.process_runner_events(events, cx);
                    if state_changed {
                        view.sync_queue_view(cx);
                    }
                    for (path, done, total) in progress_updates {
                        if let Some(badge) = view
                            .active_job
                            .as_ref()
                            .and_then(|job| job.running_progress.get(&path))
                        {
                            badge.update(cx, |badge, cx| {
                                if badge.entries.is_none_or(|(previous, _)| done > previous) {
                                    badge.entries = Some((done, total));
                                    cx.notify();
                                }
                            });
                        }
                    }
                    if view.log_dirty && view.last_log_save.elapsed() >= Duration::from_secs(1) {
                        view.save_job_log(tab_id, false);
                    }
                    let second = view
                        .active_job
                        .as_ref()
                        .map_or(0, |job| job.started.elapsed().as_secs());
                    if state_changed || second != elapsed_second {
                        elapsed_second = second;
                        view.sync_job_summary(cx);
                    }
                    if done || (state_changed && view.log_dialog.is_some()) {
                        cx.notify();
                    }
                });
                if update.is_err() || done {
                    break;
                }
            }
        }));
        cx.notify();
    }

    pub(super) fn stop_job(&mut self) {
        if let Some(job) = &self.active_job {
            job.stop.store(true, Ordering::Relaxed);
        }
    }

    pub(super) fn process_runner_events(
        &mut self,
        events: Vec<RunnerEvent>,
        cx: &mut Context<Self>,
    ) {
        for event in events {
            match event {
                RunnerEvent::FileStarted { entry, .. } => {
                    let Some(job) = &mut self.active_job else {
                        continue;
                    };
                    let tab_id = job.tab_id;
                    let file_id = entry.file_id;
                    job.running_progress.insert(
                        entry.path.clone(),
                        cx.new(|_| queue::RunningProgress { entries: None }),
                    );
                    self.update_job_file_entry(tab_id, entry);
                    self.apply_queue_file_state(tab_id, file_id, FileStatus::Running, None);
                }
                RunnerEvent::FileFinished { entry, progress } => {
                    let Some(job) = &mut self.active_job else {
                        continue;
                    };
                    let tab_id = job.tab_id;
                    job.completed += 1;
                    let file_id = entry.file_id;
                    let status = entry.status;
                    let failure_detail = entry.error.clone();
                    if let Some(badge) = job.running_progress.remove(&entry.path)
                        && let Some((done, total)) = progress
                    {
                        badge.update(cx, |badge, cx| {
                            badge.entries = Some((done, total));
                            cx.notify();
                        });
                    }
                    self.update_job_file_entry(tab_id, entry);
                    self.apply_queue_file_state(tab_id, file_id, status, failure_detail);
                    self.log_dirty = true;
                }
                RunnerEvent::Finished {
                    aborted,
                    finished_at,
                    stop_reason,
                    totals,
                    static_webp_dimension_limit_retained,
                } => {
                    if let Some(worker) = self.worker.take() {
                        let _ = worker.join();
                    }
                    if let Some(job) = self.active_job.take() {
                        let tab_id = job.tab_id;
                        let duration = job.started.elapsed();
                        self.finalize_log(
                            tab_id,
                            aborted,
                            finished_at,
                            stop_reason.clone(),
                            duration,
                        );
                        if let Some(log) = self.latest_log(tab_id) {
                            let states: Vec<_> = log
                                .files
                                .iter()
                                .map(|f| (f.file_id, f.status, f.error.clone()))
                                .collect();
                            for (id, status, error) in states {
                                self.apply_queue_file_state(tab_id, id, status, error);
                            }
                        }
                        self.save_job_log(tab_id, true);
                        self.completion_summaries.insert(
                            tab_id,
                            CompletionSummary {
                                totals,
                                duration,
                                static_webp_dimension_limit_retained,
                            },
                        );
                        if aborted {
                            self.banner = stop_reason;
                        }
                    }
                }
            }
        }
    }
}
