mod dialogs;
mod files;
mod header;
mod jobs;
mod logs;
mod progress;
mod queue;
mod root;
mod settings;
mod shortcuts;
mod tabs;

use files::PathDialogPurpose;

use std::{
    cell::Cell,
    collections::{HashMap, HashSet, VecDeque},
    fs,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver},
    },
    thread,
    time::{Duration, Instant},
};

use crate::i18n::tr;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::{
    Context, Entity, FocusHandle, Focusable, IntoElement, KeyDownEvent, MouseButton,
    MouseDownEvent, PathPromptOptions, Pixels, Render, ScrollHandle, StatefulInteractiveElement,
    Window,
    base::{
        Disableable, Scrollbar, ScrollbarMode, SelectableText, TextSelection, TextSelectionHandle,
        TextSelectionLayer, VirtualListScrollHandle, v_virtual_list,
    },
    component::ActiveTheme,
    component::IndexPath,
    component::{
        Icon, Sizable,
        button::{Button, ButtonGroup, ButtonVariants},
        input::{Input, InputEvent, InputState},
        menu::{ContextMenuExt, DropdownMenu, PopupMenuItem},
        select::{SearchableVec, Select, SelectEvent, SelectState},
        tab::{Tab, TabBar},
        tag::Tag,
        tooltip::Tooltip,
    },
    div,
    prelude::*,
    px, relative, rems, size,
};
use uuid::Uuid;

use crate::{
    config::{self, AppConfig, OptProfile},
    job_log::{FileJobLog, FileStatus, JobLog, timestamp_now},
    log_store,
    runner::{self, JobSnapshot, RunnerEvent, RunnerFile},
    validation,
};

const APP_TITLE: &str = "CBZ Optimizer";
const FILE_STATUS_COLUMN_WIDTH: f32 = 180.;
const FILE_LOG_COLUMN_WIDTH: f32 = 40.;
const QUEUE_SCROLLBAR_GUTTER_WIDTH: f32 = 16.;
#[derive(Clone, Copy)]
enum JobTarget {
    AllVisible,
    SelectedVisible,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SettingsCategory {
    General,
    AnimatedWebp,
}

const HELP_TEXT: &str = r#"TABS AND PROFILES
Use + to add a tab. Click a tab to switch profiles. Right-click a tab to rename, duplicate, move or delete it. A duplicate copies the profile into a new empty queue. Each tab keeps its own settings, queue, selection, filters, results and logs.

SETTINGS: GENERAL
Profile name is required. Image size presets are iPad (2048×1536, default), iPad Air (2360×1640), iPad Pro (2732×2048), Kindle (1264×1680), HD (1280×720), Full HD (1920×1080), 4K (3840×2160), and Custom. Maximum width and height are only editable with Custom; each value must be positive and no greater than 65535 pixels.
Output format can be JPEG, PNG, WebP, AVIF or Original. Quality is 1–100 (default 85) and is enabled for JPEG, or Original when Convert Only is off. Animated WebP encoding uses the saved quality setting. Static resize filters are Bilinear, Catmull-Rom (default) and Lanczos3.
Convert Only skips static resizing and passes through matching static formats. Animated GIFs are still converted to animated WebP without resizing; animated WebP can pass through in WebP or Original mode. Output directory is blank by default (write beside the input); suffix defaults to _new. Existing output can be skipped (default), overwritten or renamed. Threads accepts 0–256; 0 selects the automatic thread budget. Log mode is CLI, Silent, Both or File. Keep job log history retains up to 20 runs per tab when enabled; otherwise only the latest run is kept.

SETTINGS: ANIMATED WEBP
Animated WebP/GIF resize filters are Bilinear (default), Catmull-Rom and Lanczos3. Keyframes can be Bounded (default) or Disabled. Disabled ignores the interval fields. Bounded intervals default to kmin 3 and kmax 5; require 0 <= kmin < kmax <= 65535, kmax >= 2, and kmin > kmax / 2 using integer division. Output policy is Always use encoded output (default) or Keep original if larger. The latter keeps the source animation entry when encoding would increase its size.
Switch categories without losing edits. Save validates and stores both categories; Cancel discards all edits; Reset to defaults resets the whole profile draft and does not save until you choose Save.

ADD FILES
Add ZIP, CBZ, RAR, CBR or EPUB archives with Add Files, drag and drop, or Ctrl+V with paths. Add Folder or drop a folder to add supported archives from its immediate children. Duplicate paths are ignored within a tab.

SELECT AND FILTER
Click a row to select it; Ctrl-click toggles a row and Shift-click selects a range. Up/Down moves the selection; Shift+Up/Down extends it. Ctrl+A selects all visible rows, Ctrl+C copies selected paths, Ctrl+V adds paths, and Delete removes selected queue entries. The filename and status filters control which rows are visible. All runs every visible row; the target toggle switches to Selected, which runs selected visible rows only.

RUN, PROGRESS AND CANCEL
Only one job can run across the application. Progress shows completed files and elapsed time. Each Running badge shows its archive image-entry progress. File states are Pending, Running, Completed, Skipped, Error or Cancelled. The status line shows job counts, successful input/output sizes, reduction and duration. Skipped, failed or cancelled files are excluded from size totals. Stop requests cooperative cancellation; wait for workers to finish before starting another job. Completed outputs are kept, unfinished temporary files are removed, and unstarted work is marked Cancelled.

LOGS AND HISTORY
Open a row's File Log for that archive or Job Log for the whole run. Logs include status, output path, sizes, reduction, errors and duration, and can be copied or exported. Log mode controls automatic JSON export: File and Both write job logs under the application's exports folder; interactive logs remain available in every mode.

APP SETTINGS AND SAVED DATA
Use the application menu for Theme, Language (English, 日本語, 中文), Help and About. Theme, language, and window position/size are shared across tabs. Profile settings are saved to cbz-opt-gui.toml beside the GUI executable, or in the existing directory named by CBZ_OPT_GUI_CONFIG_DIR. Logs and exports are saved directly in CBZ_OPT_GUI_CONFIG_DIR when it names an existing directory; otherwise they use %APPDATA%\cbz-tools-optimizer, then %LOCALAPPDATA%\cbz-tools-optimizer, and finally the GUI executable directory. On first launch, a legacy single-profile cbz-opt-gui.toml is converted in place to the current tabbed format. If a configuration cannot be read or converted, the original file is preserved and saving is disabled."#;
const SAVE_DISABLED: &str =
    "Configuration saving is disabled to protect the existing configuration file.";
const POLL_INTERVAL: Duration = Duration::from_millis(40);

struct QueuedFile {
    id: Uuid,
    path: PathBuf,
    canonical_path: PathBuf,
    status: FileStatus,
    failure_detail: Option<String>,
}

#[derive(Default)]
struct FileSelection {
    revision: u64,
    selected: HashSet<Uuid>,
    anchor: Option<Uuid>,
    cursor: Option<Uuid>,
}

impl FileSelection {
    fn clear(&mut self) {
        self.revision += 1;
        self.selected.clear();
        self.anchor = None;
        self.cursor = None;
    }

    fn select_only(&mut self, id: Uuid) {
        self.revision += 1;
        self.selected.clear();
        self.selected.insert(id);
        self.anchor = Some(id);
        self.cursor = Some(id);
    }

    fn select_all(&mut self, files: &[QueuedFile], visible: &[usize]) {
        self.revision += 1;
        self.selected = visible
            .iter()
            .filter_map(|&index| files.get(index).map(|file| file.id))
            .collect();
        self.anchor = visible
            .first()
            .and_then(|&index| files.get(index))
            .map(|file| file.id);
        self.cursor = visible
            .last()
            .and_then(|&index| files.get(index))
            .map(|file| file.id);
        if visible.is_empty() {
            self.clear();
        }
    }

    fn move_cursor(
        &mut self,
        files: &[QueuedFile],
        visible: &[usize],
        delta: isize,
        extend: bool,
    ) -> Option<Uuid> {
        if visible.is_empty() {
            return None;
        }
        let index_of = |id: Option<Uuid>| {
            id.and_then(|id| {
                visible
                    .iter()
                    .position(|&file_index| files.get(file_index).is_some_and(|file| file.id == id))
            })
        };
        let current = index_of(self.cursor)
            .or_else(|| index_of(self.anchor))
            .or_else(|| {
                visible.iter().position(|&file_index| {
                    files
                        .get(file_index)
                        .is_some_and(|file| self.selected.contains(&file.id))
                })
            })
            .unwrap_or(0);
        let next = if delta < 0 {
            current.saturating_sub(delta.unsigned_abs())
        } else {
            current
                .saturating_add(delta as usize)
                .min(visible.len().saturating_sub(1))
        };
        let id = files.get(visible[next])?.id;
        self.revision += 1;
        if extend {
            let anchor_index = index_of(self.anchor).unwrap_or(next);
            if self.anchor.is_none() {
                self.anchor = Some(id);
            }
            let lo = anchor_index.min(next);
            let hi = anchor_index.max(next);
            self.selected.clear();
            self.selected.extend(
                visible[lo..=hi]
                    .iter()
                    .filter_map(|&file_index| files.get(file_index).map(|file| file.id)),
            );
            self.cursor = Some(id);
        } else {
            self.select_only(id);
        }
        Some(id)
    }

    fn click(
        &mut self,
        files: &[QueuedFile],
        visible: &[usize],
        index: usize,
        ctrl: bool,
        shift: bool,
    ) {
        let Some(file) = files.get(index) else { return };
        let id = file.id;
        self.revision += 1;
        if shift {
            if visible.is_empty() {
                return;
            }
            let end = visible.iter().position(|&i| i == index).unwrap_or(0);
            let start = self
                .anchor
                .and_then(|anchor| {
                    visible
                        .iter()
                        .position(|&i| files.get(i).is_some_and(|f| f.id == anchor))
                })
                .unwrap_or(end);
            if self.anchor.is_none() {
                self.anchor = Some(id);
            }
            if !ctrl {
                self.selected.clear();
            }
            for &i in &visible[start.min(end)..=start.max(end)] {
                if let Some(file) = files.get(i) {
                    self.selected.insert(file.id);
                }
            }
            self.cursor = Some(id);
        } else if ctrl {
            if !self.selected.remove(&id) {
                self.selected.insert(id);
                self.anchor = Some(id);
            }
            self.cursor = Some(id);
        } else if self.selected.len() == 1 && self.selected.contains(&id) {
            self.clear();
        } else {
            self.select_only(id);
        }
    }
}

struct TabState {
    profile: OptProfile,
    settings_expanded: bool,
    settings_category: SettingsCategory,
    settings_error: Option<String>,
    name: Entity<InputState>,
    fields: HashMap<&'static str, Entity<InputState>>,
    draft: crate::profile::ProfileSettings,
    file_filter: Entity<InputState>,
    file_filter_text: String,
    files: Vec<QueuedFile>,
    file_index: HashMap<Uuid, usize>,
    revision: u64,
    selection: FileSelection,
    run_selected_only: bool,
    status_filter: Option<String>,
    draft_log_history: bool,
}

impl TabState {
    fn new(profile: OptProfile, window: &mut Window, cx: &mut Context<OptimizerApp>) -> Self {
        let name_value = profile.display_name.clone();
        let name = cx.new(|cx| {
            let mut state = InputState::new(window, cx).placeholder("Profile name");
            state.set_value(name_value, window, cx);
            state
        });
        let fields = settings::make_fields(&profile.settings, window, cx);
        let draft = profile.settings.clone();
        let file_filter = cx.new(|cx| InputState::new(window, cx).placeholder("Filter files..."));
        let filter_tab_id = profile.id;
        cx.subscribe(&file_filter, move |this, filter, event: &InputEvent, cx| {
            if !matches!(event, InputEvent::Change) || this.active_job.is_some() {
                return;
            }
            let value = filter.read(cx).value().to_string();
            let changed = if let Some(tab) = this
                .tabs
                .iter_mut()
                .find(|tab| tab.profile.id == filter_tab_id)
                && tab.file_filter_text != value
            {
                tab.file_filter_text = value;
                tab.selection.clear();
                true
            } else {
                false
            };
            if changed {
                if this.selected_id() == Some(filter_tab_id) {
                    this.queue_scroll
                        .scroll_to_item(0, gpui_kit::ScrollStrategy::Top);
                }
                cx.notify();
            }
        })
        .detach();
        Self {
            draft_log_history: profile.keep_job_log_history,
            profile,
            settings_expanded: false,
            settings_category: SettingsCategory::General,
            settings_error: None,
            name,
            fields,
            draft,
            file_filter,
            file_filter_text: String::new(),
            files: Vec::new(),
            file_index: HashMap::new(),
            revision: 0,
            selection: FileSelection::default(),
            run_selected_only: false,
            status_filter: None,
        }
    }
}

struct ActiveJob {
    tab_id: Uuid,
    total: usize,
    completed: usize,
    started: Instant,
    running_progress: HashMap<String, Entity<queue::RunningProgress>>,
    stop: Arc<AtomicBool>,
}

#[derive(Clone, Copy)]
struct CompletionSummary {
    totals: Option<runner::JobTotals>,
    duration: Duration,
}

struct FileRow {
    file_id: Uuid,
    original_index: usize,
    path: String,
    tooltip_path: String,
    status: String,
    status_type: FileStatus,
    running_progress: Option<Entity<queue::RunningProgress>>,
    selected: bool,
    log_enabled: bool,
    height: Pixels,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
struct RowMeasurementKey {
    text_width_bits: u32,
    font_size_bits: u32,
    line_height_bits: u32,
    scale_factor_bits: u32,
    font_style: String,
    line_clamp: Option<usize>,
}

struct RowHeightCache {
    key: RowMeasurementKey,
    heights: HashMap<Uuid, Pixels>,
}

struct LastRowLayout {
    tab_id: Uuid,
    key: RowMeasurementKey,
    file_ids: Vec<Uuid>,
    heights: Vec<Pixels>,
}

pub struct OptimizerApp {
    config: AppConfig,
    config_save_allowed: bool,
    tabs: Vec<TabState>,
    selected_tab_id: Option<Uuid>,
    app_focus: FocusHandle,
    queue_focus: FocusHandle,
    queue_scroll: VirtualListScrollHandle,
    row_height_caches: VecDeque<RowHeightCache>,
    last_row_layout: Option<LastRowLayout>,
    cached_rows: Option<queue::CachedRows>,
    tab_scroll: ScrollHandle,
    settings_scroll: ScrollHandle,
    tab_context_target: Rc<Cell<Option<Uuid>>>,
    status_filter_select: Entity<SelectState<SearchableVec<String>>>,
    status_filter_select_options: Vec<String>,
    status_filter_select_tab: Option<Uuid>,
    status_filter_select_value: String,
    active_job: Option<ActiveJob>,
    receiver: Option<Arc<Mutex<Receiver<RunnerEvent>>>>,
    worker: Option<thread::JoinHandle<()>>,
    runner_task: Option<gpui_kit::Task<()>>,
    log_indices: HashMap<Uuid, HashMap<Uuid, usize>>,
    log_writer: log_store::LogWriter,
    last_log_save: Instant,
    log_dirty: bool,
    completion_summaries: HashMap<Uuid, CompletionSummary>,
    histories: HashMap<Uuid, Vec<Arc<JobLog>>>,
    file_logs: HashMap<(Uuid, Uuid), (Arc<FileJobLog>, usize, usize)>,
    history_job_id: Option<Uuid>,
    exporting: bool,
    log_selection: TextSelectionHandle,
    help_selections: Vec<TextSelectionHandle>,
    log_copy_text: String,
    log_all_selected: bool,
    help_all_selected: bool,
    banner: Option<String>,
    show_about: bool,
    show_help: bool,
    delete_tab_id: Option<Uuid>,
    rename_tab_id: Option<Uuid>,
    rename_input: Entity<InputState>,
    rename_error: Option<String>,
    log_dialog: Option<(Uuid, Option<Uuid>)>,
    last_window_position: Option<[f32; 4]>,
    last_position_write: Instant,
    cleanup_on_drop: bool,
}

impl OptimizerApp {
    pub fn new(
        mut config: AppConfig,
        load_warning: Option<String>,
        config_save_allowed: bool,
        prepare_logs: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        config.normalize();
        let initial_window_position = window.bounds().origin;
        let mut warnings = load_warning.into_iter().collect::<Vec<_>>();
        if prepare_logs {
            match log_store::prepare_session() {
                Ok(log_warnings) => warnings.extend(log_warnings),
                Err(error) => warnings.push(error),
            }
        }
        let mut banner = (!warnings.is_empty()).then(|| warnings.join(" "));
        let tabs: Vec<TabState> = config
            .tabs
            .iter()
            .cloned()
            .map(|profile| TabState::new(profile, window, cx))
            .collect();
        let select_tab_id = config.selected_tab_id;
        let selected_tab =
            select_tab_id.and_then(|id| tabs.iter().find(|tab| tab.profile.id == id));
        let status_filter_select_options = status_select_options(selected_tab);
        let status_filter_select_value = selected_tab
            .and_then(|tab| tab.status_filter.clone())
            .unwrap_or_else(|| "ALL".to_owned());
        let select_index = status_filter_select_options
            .iter()
            .position(|option| option == &status_filter_select_value)
            .map(IndexPath::new);
        let status_filter_select = cx.new(|cx| {
            SelectState::new(
                SearchableVec::new(status_filter_select_options.clone()),
                select_index,
                window,
                cx,
            )
        });
        cx.subscribe(
            &status_filter_select,
            |this, _, event: &SelectEvent<SearchableVec<String>>, cx| {
                let SelectEvent::Confirm(value) = event;
                let Some(tab_id) = this.selected_id() else {
                    return;
                };
                this.set_filter(tab_id, value.clone().filter(|value| value != "ALL"));
                cx.notify();
            },
        )
        .detach();
        let tab_scroll = ScrollHandle::new();
        let initial_tab_index = config
            .selected_tab_id
            .and_then(|selected_id| {
                config
                    .tabs
                    .iter()
                    .position(|profile| profile.id == selected_id)
            })
            .unwrap_or_default();
        tab_scroll.scroll_to_item(initial_tab_index);
        let rename_input = cx.new(|cx| InputState::new(window, cx).placeholder("Tab name"));
        let log_selection = TextSelectionHandle::new("", cx);
        let help_selections = (0..1).map(|_| TextSelectionHandle::new("", cx)).collect();
        let mut histories = HashMap::new();
        let (log_writer, saved) = log_store::LogWriter::new();
        let mut log_indices = HashMap::new();
        cx.spawn(async move |this, cx| {
            let mut saved = saved;
            loop {
                let result = cx
                    .background_executor()
                    .spawn(async move {
                        let result = saved.recv();
                        (saved, result)
                    })
                    .await;
                saved = result.0;
                if result.1.is_err() {
                    break;
                }
                if this
                    .update(cx, |view, cx| {
                        let errors = view.log_writer.take_errors();
                        if !errors.is_empty() {
                            view.banner = Some(errors.join(" "));
                        }
                        cx.notify();
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        if prepare_logs {
            for profile in &config.tabs {
                match log_store::load_history(profile.id) {
                    Ok(mut history) => {
                        history.truncate(if profile.keep_job_log_history { 20 } else { 1 });
                        for log in &mut history {
                            if log.finished_at.is_none() {
                                log.aborted = true;
                                log.stop_reason = Some(
                                    "Previous app session ended before the job completed.".into(),
                                );
                                for file in &mut log.files {
                                    let file = Arc::make_mut(file);
                                    if matches!(
                                        file.status,
                                        FileStatus::Pending | FileStatus::Running
                                    ) {
                                        file.status = FileStatus::Cancelled;
                                        file.error.clone_from(&log.stop_reason);
                                    }
                                }
                            }
                        }
                        let history: Vec<_> = history.into_iter().map(Arc::new).collect();
                        if let Some(latest) = history.first() {
                            log_indices.insert(
                                profile.id,
                                latest
                                    .files
                                    .iter()
                                    .enumerate()
                                    .map(|(i, file)| (file.file_id, i))
                                    .collect(),
                            );
                        }
                        log_writer.save(profile.id, history.clone(), false, false);
                        histories.insert(profile.id, history);
                    }
                    Err(error) => {
                        if let Some(message) = &mut banner {
                            message.push(' ');
                            message.push_str(&error);
                        } else {
                            banner = Some(error);
                        }
                    }
                }
            }
        }
        Self {
            selected_tab_id: config.selected_tab_id,
            config,
            config_save_allowed,
            tabs,
            app_focus: cx.focus_handle(),
            queue_focus: cx.focus_handle(),
            queue_scroll: VirtualListScrollHandle::new(),
            row_height_caches: VecDeque::new(),
            last_row_layout: None,
            cached_rows: None,
            tab_scroll,
            settings_scroll: ScrollHandle::new(),
            tab_context_target: Rc::new(Cell::new(None)),
            status_filter_select,
            status_filter_select_options,
            status_filter_select_tab: select_tab_id,
            status_filter_select_value,
            active_job: None,
            receiver: None,
            worker: None,
            runner_task: None,
            log_indices,
            log_writer,
            last_log_save: Instant::now(),
            log_dirty: false,
            completion_summaries: HashMap::new(),
            histories,
            file_logs: HashMap::new(),
            history_job_id: None,
            exporting: false,
            log_selection,
            help_selections,
            log_copy_text: String::new(),
            log_all_selected: false,
            help_all_selected: false,
            banner,
            show_about: false,
            show_help: false,
            delete_tab_id: None,
            rename_tab_id: None,
            rename_input,
            rename_error: None,
            log_dialog: None,
            last_window_position: Some([
                initial_window_position.x.as_f32(),
                initial_window_position.y.as_f32(),
                window.bounds().size.width.as_f32(),
                window.bounds().size.height.as_f32(),
            ]),
            last_position_write: Instant::now(),
            cleanup_on_drop: prepare_logs,
        }
    }

    fn selected_index(&self) -> Option<usize> {
        self.selected_tab_id
            .and_then(|id| self.tabs.iter().position(|tab| tab.profile.id == id))
    }

    fn selected_id(&self) -> Option<Uuid> {
        self.selected_index()
            .map(|index| self.tabs[index].profile.id)
    }

    fn settings_mode_active(&self) -> bool {
        self.selected_index()
            .is_some_and(|index| self.tabs[index].settings_expanded)
    }

    fn locked(&self, tab_id: Uuid) -> bool {
        self.active_job
            .as_ref()
            .is_some_and(|job| job.tab_id == tab_id)
    }

    fn can_start(&self) -> bool {
        self.active_job.is_none()
            && !self.log_writer.finalizing()
            && self.selected_index().is_some_and(|index| {
                let tab = &self.tabs[index];
                !tab.visible_indices().is_empty()
                    && validation::validate_profile(&tab.profile).is_ok()
            })
    }

    fn config_snapshot(&self) -> AppConfig {
        let mut next = self.config.clone();
        next.tabs = self.tabs.iter().map(|tab| tab.profile.clone()).collect();
        next.selected_tab_id = self.selected_tab_id;
        next
    }

    fn save_config(&mut self) {
        self.config = self.config_snapshot();
        if !self.config_save_allowed {
            self.banner = Some(SAVE_DISABLED.to_owned());
        } else if let Err(error) = config::save(&self.config) {
            self.banner = Some(error);
        }
    }

    fn select_theme(&mut self, name: String, cx: &mut Context<Self>) {
        let name = crate::theme::resolve_theme_name(&name, cx);
        if !crate::theme::apply(&name, cx) {
            self.banner = Some(format!("The theme '{name}' is not available."));
            cx.notify();
            return;
        }

        let mut next = self.config_snapshot();
        next.theme = name;
        self.config = next;
        if !self.config_save_allowed {
            self.banner = Some(SAVE_DISABLED.to_owned());
        } else if let Err(error) = config::save(&self.config) {
            self.banner = Some(error);
        }
        cx.notify();
    }

    fn save_settings(&mut self, tab_id: Uuid, cx: &mut Context<Self>) {
        if self.locked(tab_id) {
            return;
        }
        let Some(index) = self.tabs.iter().position(|tab| tab.profile.id == tab_id) else {
            return;
        };
        let tab = &self.tabs[index];
        let settings = match settings::read_fields(tab, cx) {
            Ok(settings) => settings,
            Err(error) => {
                self.tabs[index].settings_error = Some(error);
                cx.notify();
                return;
            }
        };
        let profile = OptProfile {
            id: tab.profile.id,
            display_name: tab.name.read(cx).value().to_string().trim().to_owned(),
            settings,
            keep_job_log_history: tab.draft_log_history,
        };
        if let Err(errors) = validation::validate_profile(&profile) {
            self.tabs[index].settings_error = Some(errors.join(" "));
            cx.notify();
            return;
        }
        if !self.config_save_allowed {
            self.tabs[index].settings_error = Some(SAVE_DISABLED.to_owned());
            cx.notify();
            return;
        }
        let mut next = self.config_snapshot();
        if let Some(target) = next.tabs.iter_mut().find(|target| target.id == tab_id) {
            *target = profile.clone();
        }
        if let Err(error) = config::save(&next) {
            self.tabs[index].settings_error = Some(error);
            cx.notify();
            return;
        }
        self.tabs[index].profile = profile;
        if let Some(history) = self.histories.get_mut(&tab_id) {
            history.truncate(if self.tabs[index].profile.keep_job_log_history {
                20
            } else {
                1
            });
            self.log_writer.save(tab_id, history.clone(), false, false);
        }
        self.tabs[index].settings_error = None;
        self.tabs[index].settings_expanded = false;
        self.config = next;
        cx.notify();
    }

    fn cancel_settings(&mut self, tab_id: Uuid, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(tab) = self.tabs.iter_mut().find(|tab| tab.profile.id == tab_id) {
            let profile = tab.profile.clone();
            tab.draft_log_history = profile.keep_job_log_history;
            tab.name.update(cx, |state, cx| {
                state.set_value(profile.display_name, window, cx)
            });
            tab.fields = settings::make_fields(&profile.settings, window, cx);
            tab.draft = profile.settings;
            tab.settings_error = None;
            tab.settings_expanded = false;
        }
        cx.notify();
    }

    fn modal_open(&self) -> bool {
        self.show_about
            || self.show_help
            || self.delete_tab_id.is_some()
            || self.rename_tab_id.is_some()
            || self.log_dialog.is_some()
    }

    fn clear_dialog_text_selection(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        TextSelection::clear(window, cx);
        self.log_selection.set_local_selection(false, cx);
        for selection in &self.help_selections {
            selection.set_local_selection(false, cx);
        }
        self.log_all_selected = false;
        self.help_all_selected = false;
    }

    fn dismiss_top_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.clear_dialog_text_selection(window, cx);
        if self.log_dialog.take().is_some() {
            return;
        }
        if self.rename_tab_id.take().is_some() {
            self.rename_error = None;
            return;
        }
        if self.delete_tab_id.take().is_some() {
            return;
        }
        if self.show_about {
            self.show_about = false;
            return;
        }
        if self.show_help {
            self.show_help = false;
        }
    }

    fn persist_window_bounds(&mut self, window: &Window) {
        if !self.config_save_allowed
            || self.last_position_write.elapsed() < Duration::from_millis(500)
        {
            return;
        }
        let bounds = window.bounds();
        let next = [
            bounds.origin.x.as_f32(),
            bounds.origin.y.as_f32(),
            bounds.size.width.as_f32(),
            bounds.size.height.as_f32(),
        ];
        if self
            .last_window_position
            .is_some_and(|old| old.iter().zip(next).all(|(a, b)| (a - b).abs() < 1.0))
        {
            return;
        }
        self.last_window_position = Some(next);
        self.last_position_write = Instant::now();
        self.config.window_x = Some(next[0]);
        self.config.window_y = Some(next[1]);
        self.config.window_width = Some(next[2]);
        self.config.window_height = Some(next[3]);
        self.config.tabs = self.tabs.iter().map(|tab| tab.profile.clone()).collect();
        self.config.selected_tab_id = self.selected_tab_id;
        if let Err(error) = config::save(&self.config) {
            self.banner = Some(error);
        }
    }
}

impl Drop for OptimizerApp {
    fn drop(&mut self) {
        self.stop_job();
        if let Some(worker) = self.worker.take() {
            while !worker.is_finished() {
                self.drain_closing_events();
                thread::sleep(Duration::from_millis(5));
            }
            let _ = worker.join();
            // At most 256 queued events remain once the producer has exited.
            self.drain_closing_events();
        }
        if let Some((tab_id, duration)) = self
            .active_job
            .as_ref()
            .map(|job| (job.tab_id, job.started.elapsed()))
        {
            if self
                .latest_log(tab_id)
                .is_some_and(|log| log.finished_at.is_none())
            {
                self.finalize_log(
                    tab_id,
                    true,
                    timestamp_now(),
                    Some("Optimization worker ended unexpectedly.".into()),
                    duration,
                );
            }
            self.save_job_log(tab_id, true);
        }
        self.log_writer.finish();
        let errors = self.log_writer.take_errors();
        if !errors.is_empty() {
            rfd::MessageDialog::new()
                .set_title(APP_TITLE)
                .set_level(rfd::MessageLevel::Error)
                .set_description(errors.join("\n"))
                .show();
        }
        if self.cleanup_on_drop && !self.log_writer.had_failure() {
            let _ = log_store::cleanup_session();
        }
    }
}

impl Render for OptimizerApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        window.set_window_title(APP_TITLE);
        self.persist_window_bounds(window);
        let settings_mode = self.settings_mode_active();
        let modal_owns_keyboard = self.show_about
            || self.show_help
            || self.delete_tab_id.is_some()
            || self.log_dialog.is_some();
        if (modal_owns_keyboard || (settings_mode && !self.any_text_input_focused(window, cx)))
            && !self.app_focus.is_focused(window)
        {
            self.app_focus.focus(window, cx);
        }
        div()
            .id("app-root")
            .size_full()
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .track_focus(&self.app_focus)
            .on_key_down(
                cx.listener(|this, event, window, cx| this.handle_shortcut(event, window, cx)),
            )
            .on_drop::<gpui_kit::ExternalPaths>(cx.listener(
                |this, paths: &gpui_kit::ExternalPaths, _, cx| {
                    if this.settings_mode_active() {
                        return;
                    }
                    if let Some(id) = this.selected_id() {
                        this.add_paths(id, paths.0.iter().cloned());
                        cx.notify();
                    }
                },
            ))
            .children(self.render_root_main_content(window, cx))
            .children(self.render_root_feedback(cx))
    }
}

fn display_file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string_lossy().into_owned())
}

fn format_file_count(count: usize) -> String {
    format!("{count} file{}", if count == 1 { "" } else { "s" })
}

fn file_status_text(file: &QueuedFile) -> String {
    status_text(file.status)
}

fn status_options(tab: &TabState) -> Vec<String> {
    let mut seen = HashSet::new();
    tab.files
        .iter()
        .map(file_status_text)
        .filter(|status| seen.insert(status.clone()))
        .collect()
}

fn status_select_options(tab: Option<&TabState>) -> Vec<String> {
    let mut options = vec!["ALL".to_owned()];
    if let Some(tab) = tab {
        options.extend(status_options(tab));
        if let Some(selected) = &tab.status_filter
            && !options.contains(selected)
        {
            options.push(selected.clone());
        }
    }
    options
}

fn status_text(status: FileStatus) -> String {
    tr(&format!("{status:?}"))
}

fn format_log_entry(entry: &FileJobLog, index: usize, total: usize) -> String {
    let mut text = format!(
        "[{index}/{total}] {}\nInput: {}\nStatus: {}\n",
        entry.file_name,
        entry.path,
        status_text(entry.status)
    );
    if let Some(started) = &entry.started_at {
        text.push_str(&format!("Started: {started}\n"));
    }
    if let Some(finished) = &entry.finished_at {
        text.push_str(&format!("Finished: {finished}\n"));
    }
    if let Some(duration) = entry.duration_ms {
        text.push_str(&format!("Duration: {:.1}s\n", duration as f64 / 1000.0));
    }
    if let Some(output) = &entry.output_path {
        text.push_str(&format!("Output: {output}\n"));
    }
    if let (Some(input), Some(output)) = (entry.input_bytes, entry.output_bytes) {
        let saved = if input == 0 {
            0.0
        } else {
            100.0 * (1.0 - output as f64 / input as f64)
        };
        text.push_str(&format!(
            "Input size: {}\nOutput size: {}\nReduction: {saved:.1}%\n",
            cbz_tools_optimizer_core::format_size(input),
            cbz_tools_optimizer_core::format_size(output)
        ));
    }
    if let Some(detail) = &entry.detail {
        text.push_str(&format!("{detail}\n"));
    }
    if let Some(error) = &entry.error {
        text.push_str(&format!("Error: {error}\n"));
    }
    text
}

fn format_duration(duration: Duration) -> String {
    let seconds = duration.as_secs();
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

fn open_external_url(url: &str) -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        #[link(name = "shell32")]
        unsafe extern "system" {
            fn ShellExecuteW(
                window: *mut std::ffi::c_void,
                operation: *const u16,
                file: *const u16,
                parameters: *const u16,
                directory: *const u16,
                show_command: i32,
            ) -> isize;
        }
        let operation: Vec<u16> = "open\0".encode_utf16().collect();
        let target: Vec<u16> = std::ffi::OsStr::new(url)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let result = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                operation.as_ptr(),
                target.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                1,
            )
        };
        if result > 32 {
            Ok(())
        } else {
            Err(format!(
                "Could not open the default browser (Windows ShellExecuteW error {result})."
            ))
        }
    }
    #[cfg(not(windows))]
    {
        let _ = url;
        Err("Opening links is supported on Windows only in this build.".to_owned())
    }
}
