use super::*;

#[derive(Clone, Copy)]
pub(super) enum PathDialogPurpose {
    AddFiles(Uuid),
    AddFolder(Uuid),
    OutputDirectory(Uuid),
}

impl PathDialogPurpose {
    fn options(self) -> PathPromptOptions {
        let (files, directories, multiple, prompt) = match self {
            Self::AddFiles(_) => (true, false, true, "Select files"),
            Self::AddFolder(_) => (false, true, false, "Select folder"),
            Self::OutputDirectory(_) => (false, true, false, "Select output directory"),
        };
        PathPromptOptions {
            files,
            directories,
            multiple,
            prompt: Some(prompt.into()),
        }
    }
}

impl OptimizerApp {
    pub(super) fn add_paths(&mut self, tab_id: Uuid, paths: impl IntoIterator<Item = PathBuf>) {
        if self.active_job.is_some() {
            return;
        }
        let Some(index) = self.tabs.iter().position(|tab| tab.profile.id == tab_id) else {
            return;
        };
        let before = self.tabs[index].files.len();
        let paths = paths
            .into_iter()
            .flat_map(|path| {
                if path.is_dir() {
                    match fs::read_dir(&path) {
                        Ok(entries) => entries
                            .filter_map(Result::ok)
                            .map(|e| e.path())
                            .collect::<Vec<_>>(),
                        Err(error) => {
                            self.banner =
                                Some(format!("Could not read {}: {error}", path.display()));
                            Vec::new()
                        }
                    }
                } else {
                    vec![path]
                }
            })
            .collect::<Vec<_>>();
        for path in paths {
            if let Err(error) = self.tabs[index].add_path(path) {
                self.banner = Some(error);
            }
        }
        if self.tabs[index].files.len() != before {
            self.tabs[index].status_filter = None;
            self.completion_summaries.remove(&tab_id);
        }
    }

    pub(super) fn pick_files(&mut self, tab_id: Uuid, window: &mut Window, cx: &mut Context<Self>) {
        if self.active_job.is_some() {
            return;
        }
        self.prompt_paths(PathDialogPurpose::AddFiles(tab_id), window, cx);
    }

    pub(super) fn pick_folder(
        &mut self,
        tab_id: Uuid,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.active_job.is_some() {
            return;
        }
        self.prompt_paths(PathDialogPurpose::AddFolder(tab_id), window, cx);
    }

    pub(super) fn prompt_paths(
        &mut self,
        purpose: PathDialogPurpose,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.active_job.is_some() {
            return;
        }
        let window_handle = window.window_handle();
        let receiver = cx.prompt_for_paths(purpose.options());
        cx.spawn(async move |this, cx| match receiver.await {
            Ok(Ok(Some(paths))) if !paths.is_empty() => {
                let _ = window_handle.update(cx, |_, window, cx| {
                    let _ = this.update(cx, |this, cx| {
                        this.apply_path_selection(purpose, paths, window, cx);
                        cx.notify();
                    });
                });
            }
            Ok(Err(error)) => {
                let _ = this.update(cx, |this, cx| {
                    this.banner = Some(format!("Could not open path selection dialog: {error}"));
                    cx.notify();
                });
            }
            _ => {}
        })
        .detach();
    }

    pub(super) fn apply_path_selection(
        &mut self,
        purpose: PathDialogPurpose,
        paths: Vec<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match purpose {
            PathDialogPurpose::AddFiles(tab_id) => self.add_paths(tab_id, paths),
            PathDialogPurpose::AddFolder(tab_id) => self.add_paths(tab_id, paths),
            PathDialogPurpose::OutputDirectory(tab_id) => {
                if !self.locked(tab_id)
                    && let Some(path) = paths.first()
                    && let Some(tab) = self.tabs.iter_mut().find(|t| t.profile.id == tab_id)
                {
                    tab.fields["output_dir"].update(cx, |state, cx| {
                        state.set_value(path.to_string_lossy().into_owned(), window, cx)
                    });
                }
            }
        }
    }

    pub(super) fn remove_selected(&mut self, tab_id: Uuid) {
        if self.active_job.is_some() {
            return;
        }
        if let Some(tab) = self.tabs.iter_mut().find(|tab| tab.profile.id == tab_id) {
            let before = tab.files.len();
            tab.remove_selected();
            self.file_logs.retain(|(logged_tab, file_id), _| {
                *logged_tab != tab_id || tab.file_index.contains_key(file_id)
            });
            if tab.files.len() != before {
                self.completion_summaries.remove(&tab_id);
            }
            self.row_height_caches.clear();
            self.last_row_layout = None;
            self.cached_rows = None;
        }
    }

    pub(super) fn clear_files(&mut self, tab_id: Uuid) {
        if self.active_job.is_some() {
            return;
        }
        if let Some(tab) = self.tabs.iter_mut().find(|tab| tab.profile.id == tab_id) {
            tab.clear();
            self.file_logs
                .retain(|(logged_tab, _), _| *logged_tab != tab_id);
            self.completion_summaries.remove(&tab_id);
            self.row_height_caches.clear();
            self.last_row_layout = None;
            self.cached_rows = None;
        }
    }

    pub(super) fn apply_queue_file_state(
        &mut self,
        tab_id: Uuid,
        file_id: Uuid,
        status: FileStatus,
        failure_detail: Option<String>,
    ) {
        if let Some(tab) = self.tabs.iter_mut().find(|tab| tab.profile.id == tab_id)
            && let Some(&index) = tab.file_index.get(&file_id)
            && let Some(file) = tab.files.get_mut(index).filter(|file| file.id == file_id)
        {
            file.status = status;
            file.failure_detail = failure_detail;
            tab.revision += 1;
        }
    }

    pub(super) fn set_filter(&mut self, tab_id: Uuid, filter: Option<String>) {
        if let Some(tab) = self.tabs.iter_mut().find(|tab| tab.profile.id == tab_id)
            && tab.status_filter != filter
        {
            tab.status_filter = filter;
            tab.selection.clear();
            self.queue_scroll
                .scroll_to_item(0, gpui_kit::ScrollStrategy::Top);
        }
    }
}

impl TabState {
    fn add_path(&mut self, path: PathBuf) -> Result<bool, String> {
        let absolute = if path.is_absolute() {
            path.clone()
        } else {
            std::env::current_dir()
                .map_err(|e| format!("Could not resolve current directory: {e}"))?
                .join(&path)
        };
        let canonical = absolute
            .canonicalize()
            .map_err(|e| format!("Could not add {}: {e}", path.display()))?;
        let metadata = fs::metadata(&canonical)
            .map_err(|e| format!("Could not inspect {}: {e}", path.display()))?;
        if !metadata.is_file()
            || !cbz_tools_optimizer_core::archive::is_supported_archive_path(&absolute)
            || self
                .files
                .iter()
                .any(|file| file.canonical_path == canonical)
        {
            return Ok(false);
        }
        let id = Uuid::new_v4();
        self.file_index.insert(id, self.files.len());
        self.revision += 1;
        self.files.push(QueuedFile {
            id,
            path: absolute,
            canonical_path: canonical,
            status: FileStatus::Pending,
            failure_detail: None,
        });
        self.selection.clear();
        Ok(true)
    }

    fn remove_selected(&mut self) {
        let Some(first) = self
            .files
            .iter()
            .position(|file| self.selection.selected.contains(&file.id))
        else {
            self.selection.clear();
            return;
        };
        self.files
            .retain(|file| !self.selection.selected.contains(&file.id));
        self.file_index = self
            .files
            .iter()
            .enumerate()
            .map(|(i, file)| (file.id, i))
            .collect();
        self.revision += 1;
        self.status_filter = None;
        if self.files.is_empty() {
            self.selection.clear();
        } else {
            self.selection
                .select_only(self.files[first.min(self.files.len() - 1)].id);
        }
    }

    fn clear(&mut self) {
        self.files.clear();
        self.file_index.clear();
        self.revision += 1;
        self.selection.clear();
        self.status_filter = None;
    }

    pub(super) fn selected_visible_indices(&self) -> Vec<usize> {
        self.visible_indices()
            .into_iter()
            .filter(|&index| self.selection.selected.contains(&self.files[index].id))
            .collect()
    }

    pub(super) fn visible_indices(&self) -> Vec<usize> {
        let file_filter = self.file_filter_text.to_lowercase();
        self.files
            .iter()
            .enumerate()
            .filter_map(|(i, file)| {
                let status_matches = self
                    .status_filter
                    .as_ref()
                    .is_none_or(|filter| file_status_text(file) == *filter);
                let file_name_matches = file_filter.is_empty()
                    || display_file_name(&file.path)
                        .to_lowercase()
                        .contains(&file_filter);
                (status_matches && file_name_matches).then_some(i)
            })
            .collect()
    }
}
