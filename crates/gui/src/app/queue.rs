use super::*;
use std::collections::{HashMap, VecDeque};

use gpui_kit::base::{Scrollbar, ScrollbarMode, VirtualListScrollHandle, v_virtual_list};
use gpui_kit::{AnyElement, EventEmitter, MouseButton, MouseDownEvent, Pixels};

const STATUS_FILTER_MENU_WIDTH: f32 = 160.;
const FILE_STATUS_COLUMN_WIDTH: f32 = 100.;
const FILE_RESULT_COLUMN_WIDTH: f32 = 160.;
const FILE_LOG_COLUMN_WIDTH: f32 = 34.;
const FILE_COLUMN_GAP: f32 = 5.;

#[derive(Clone, PartialEq, Eq)]
pub(super) struct QueueSourceKey {
    pub(super) tab_id: Option<Uuid>,
    pub(super) revision: u64,
    pub(super) selection_revision: u64,
    pub(super) filter: String,
    pub(super) status_filter: Option<String>,
    pub(super) language: String,
    pub(super) locked: bool,
}

#[derive(Clone)]
pub(super) struct FileRow {
    pub(super) file_id: Uuid,
    pub(super) path: String,
    pub(super) tooltip_path: String,
    pub(super) status: String,
    pub(super) status_type: FileStatus,
    pub(super) running_progress: Option<Entity<RunningProgress>>,
    pub(super) selected: bool,
    pub(super) log_enabled: bool,
    size_label: String,
    size_detail: String,
    time_label: String,
    height: Pixels,
}

#[derive(Clone)]
pub(super) struct QueueModel {
    pub(super) key: QueueSourceKey,
    pub(super) total: usize,
    pub(super) rows: Vec<FileRow>,
    pub(super) file_filter: Option<Entity<InputState>>,
    pub(super) file_filter_disabled: bool,
    pub(super) status_options: Vec<String>,
    pub(super) status_select: Entity<SelectState<SearchableVec<String>>>,
}

#[derive(Clone, Copy)]
pub(super) enum QueueViewEvent {
    ViewClicked {
        tab_id: Uuid,
    },
    FileClicked {
        tab_id: Uuid,
        file_id: Uuid,
        control: bool,
        shift: bool,
    },
    OpenFileLog {
        tab_id: Uuid,
        file_id: Uuid,
    },
}

pub(super) struct QueueView {
    model: Option<QueueModel>,
    focus: FocusHandle,
    scroll: VirtualListScrollHandle,
    row_height_caches: VecDeque<RowHeightCache>,
    last_row_layout: Option<LastRowLayout>,
    cached_rows: Option<CachedRows>,
    status_filter_select_options: Vec<String>,
    status_filter_select_tab: Option<Uuid>,
    status_filter_select_value: String,
}

impl QueueView {
    pub(super) fn new(cx: &mut Context<Self>) -> Self {
        Self {
            model: None,
            focus: cx.focus_handle(),
            scroll: VirtualListScrollHandle::new(),
            row_height_caches: VecDeque::new(),
            last_row_layout: None,
            cached_rows: None,
            status_filter_select_options: Vec::new(),
            status_filter_select_tab: None,
            status_filter_select_value: String::new(),
        }
    }

    pub(super) fn has_key(&self, key: &QueueSourceKey) -> bool {
        self.model.as_ref().is_some_and(|model| &model.key == key)
    }

    pub(super) fn set_model(&mut self, model: QueueModel, cx: &mut Context<Self>) {
        if self.has_key(&model.key) {
            return;
        }
        self.model = Some(model);
        self.cached_rows = None;
        cx.notify();
    }

    pub(super) fn scroll_to_top(&mut self) {
        self.scroll.scroll_to_item(0, gpui_kit::ScrollStrategy::Top);
    }

    pub(super) fn scroll_to_item(&mut self, index: usize) {
        self.scroll
            .scroll_to_item(index, gpui_kit::ScrollStrategy::Nearest);
    }

    pub(super) fn clear_row_caches(&mut self) {
        self.row_height_caches.clear();
        self.last_row_layout = None;
        self.cached_rows = None;
    }

    fn render_queue(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(source_key) = self.model.as_ref().map(|model| model.key.clone()) else {
            return div().id("queue").flex_1().min_h_0().into_any_element();
        };
        let list_width = queue_list_width(window);
        let text_width = file_name_column_width(list_width, window);
        let key = measurement_key(text_width, window);
        let reusable = self.cached_rows.as_ref().is_some_and(|cache| {
            cache.key == source_key && cache.measurement == key && cache.list_width == list_width
        });
        if !reusable {
            let rows = self
                .model
                .as_ref()
                .expect("queue model exists")
                .rows
                .clone();
            let rows = self.measure_visible_rows(
                rows,
                source_key.tab_id.unwrap_or_default(),
                text_width,
                window,
            );
            let sizes = Rc::new(
                rows.iter()
                    .map(|row| size(list_width, row.height))
                    .collect(),
            );
            self.cached_rows = Some(CachedRows {
                key: source_key,
                measurement: key,
                list_width,
                rows: Rc::new(rows),
                sizes,
            });
        }

        let model = self.model.as_ref().expect("queue model exists");
        let rows = Rc::clone(&self.cached_rows.as_ref().expect("queue rows cached").rows);
        let sizes = Rc::clone(&self.cached_rows.as_ref().expect("queue sizes cached").sizes);
        let shown = rows.len();
        let total = model.total;
        let list_tab_id = model.key.tab_id.unwrap_or_default();
        let file_filter = model.file_filter.clone();
        let file_filter_text = model.key.filter.clone();
        let file_filter_disabled = model.file_filter_disabled;
        let status_options = model.status_options.clone();
        let status_filter_select = model.status_select.clone();
        let status_filter = model.key.status_filter.clone();
        let status_filter_field = self.render_status_filter(
            status_filter_select,
            status_filter,
            status_options,
            window,
            cx,
        );
        let file_filter_field =
            render_file_filter(file_filter, file_filter_text, file_filter_disabled, cx);
        let list = self.render_file_list(rows, sizes, list_tab_id, cx);

        let mut queue = div()
            .id("queue")
            .flex()
            .flex_col()
            .gap_2()
            .flex_1()
            .min_h_0();
        if let Some(header) = render_queue_header(total, file_filter_field, status_filter_field, cx)
        {
            queue = queue.child(header);
        }
        queue
            .child(self.render_queue_viewport(list, shown, total, list_tab_id, cx))
            .into_any_element()
    }

    fn render_status_filter(
        &mut self,
        select: Entity<SelectState<SearchableVec<String>>>,
        filter: Option<String>,
        select_options: Vec<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let select_value = filter.clone().unwrap_or_else(|| "ALL".to_owned());
        let selected_tab = self.model.as_ref().and_then(|model| model.key.tab_id);
        if self.status_filter_select_options != select_options
            || self.status_filter_select_tab != selected_tab
            || self.status_filter_select_value != select_value
        {
            select.update(cx, |state, cx| {
                state.set_items(SearchableVec::new(select_options.clone()), window, cx);
                state.set_selected_value(&select_value, window, cx);
            });
            self.status_filter_select_options = select_options;
            self.status_filter_select_tab = selected_tab;
            self.status_filter_select_value = select_value;
        }

        let background = if filter.is_some() {
            cx.theme().primary.opacity(0.12)
        } else {
            cx.theme().background
        };
        let border = if filter.is_some() {
            cx.theme().primary.opacity(0.55)
        } else {
            cx.theme().input
        };
        let tooltip = format!(
            "Filter displayed files by status{}",
            filter
                .as_ref()
                .map(|status| format!(": {status}"))
                .unwrap_or_default()
        );
        div()
            .id("status-filter-field")
            .w_full()
            .h(px(28.))
            .flex()
            .items_center()
            .rounded_sm()
            .border_1()
            .border_color(border)
            .bg(background)
            .tooltip(move |window, cx| Tooltip::new(tooltip.clone()).build(window, cx))
            .child(
                Select::new(&select)
                    .id("status-filter")
                    .w_full()
                    .h(px(28.))
                    .menu_width(px(STATUS_FILTER_MENU_WIDTH))
                    .accessibility_label("Filter by status"),
            )
            .into_any_element()
    }

    fn measure_visible_rows(
        &mut self,
        mut rows: Vec<FileRow>,
        tab_id: Uuid,
        text_width: Pixels,
        window: &Window,
    ) -> Vec<FileRow> {
        let text_style = window.text_style();
        let font_size = text_style.font_size.to_pixels(window.rem_size());
        let line_height = window.line_height();
        let key = measurement_key(text_width, window);
        let file_ids = rows.iter().map(|row| row.file_id).collect::<Vec<_>>();
        let restore_anchor = self.last_row_layout.as_ref().and_then(|layout| {
            if layout.tab_id != tab_id || layout.file_ids != file_ids || layout.key == key {
                return None;
            }
            let content_position = (-self.scroll.offset().y).max(px(0.));
            let mut row_top = px(0.);
            layout
                .heights
                .iter()
                .enumerate()
                .find_map(|(index, height)| {
                    let row_bottom = row_top + *height;
                    let anchor = (content_position < row_bottom
                        || index + 1 == layout.heights.len())
                    .then_some((index, (content_position - row_top).max(px(0.))));
                    row_top = row_bottom;
                    anchor
                })
        });

        if let Some(index) = self
            .row_height_caches
            .iter()
            .position(|cache| cache.key == key)
            && let Some(cache) = self.row_height_caches.remove(index)
        {
            self.row_height_caches.push_front(cache);
        } else {
            self.row_height_caches.push_front(RowHeightCache {
                key: key.clone(),
                heights: HashMap::new(),
            });
            self.row_height_caches.truncate(4);
        }

        let cache = self
            .row_height_caches
            .front_mut()
            .expect("row height cache was just inserted");
        for row in &mut rows {
            let height = cache.heights.entry(row.file_id).or_insert_with(|| {
                measure_file_name_height(
                    &row.path,
                    text_width,
                    font_size,
                    line_height,
                    &text_style,
                    window,
                )
            });
            row.height = *height;
        }
        let heights = rows.iter().map(|row| row.height).collect::<Vec<_>>();
        if let Some((anchor_index, offset_in_row)) = restore_anchor
            && let Some(anchor_height) = heights.get(anchor_index)
        {
            let prefix = heights[..anchor_index]
                .iter()
                .copied()
                .fold(px(0.), |total, height| total + height);
            let offset_in_row = offset_in_row.min((*anchor_height - px(1.)).max(px(0.)));
            self.scroll
                .set_offset(gpui_kit::point(px(0.), -(prefix + offset_in_row)));
        }
        self.last_row_layout = Some(LastRowLayout {
            tab_id,
            key,
            file_ids,
            heights,
        });
        rows
    }

    fn render_file_list(
        &self,
        row_models: Rc<Vec<FileRow>>,
        row_sizes: Rc<Vec<gpui_kit::Size<Pixels>>>,
        list_tab_id: Uuid,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        v_virtual_list(
            cx.entity(),
            "file-rows",
            row_sizes,
            move |_, range, _, cx| {
                range
                    .map(|visible_index| {
                        render_file_row(&row_models[visible_index], list_tab_id, cx)
                    })
                    .collect::<Vec<_>>()
            },
        )
        .track_scroll(&self.scroll)
        .into_any_element()
    }

    fn render_queue_viewport(
        &self,
        list: AnyElement,
        shown: usize,
        total: usize,
        list_tab_id: Uuid,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        div()
            .id("queue-viewport")
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, window, cx| {
                    if !this
                        .model
                        .as_ref()
                        .is_some_and(|model| model.file_filter_disabled)
                    {
                        cx.emit(QueueViewEvent::ViewClicked {
                            tab_id: list_tab_id,
                        });
                        this.focus.focus(window, cx);
                    }
                }),
            )
            .track_focus(&self.focus)
            .flex_1()
            .w_full()
            .flex()
            .overflow_hidden()
            .border_1()
            .border_color(cx.theme().border)
            .rounded_md()
            .child(
                div()
                    .id("queue-list-viewport")
                    .flex_1()
                    .min_w(px(0.))
                    .h_full()
                    .overflow_hidden()
                    .child(if shown == 0 {
                        div()
                            .size_full()
                            .flex()
                            .flex_col()
                            .items_center()
                            .justify_center()
                            .gap_2()
                            .child(if total == 0 {
                                "No files added yet."
                            } else {
                                "No files match the current filters."
                            })
                            .child(tr("Drop files here to add them to this tab."))
                            .into_any_element()
                    } else {
                        list
                    }),
            )
            .child(
                div()
                    .id("queue-scrollbar-gutter")
                    .relative()
                    .w(px(QUEUE_SCROLLBAR_GUTTER_WIDTH))
                    .flex_shrink_0()
                    .h_full()
                    .when(shown > 0, |gutter| {
                        gutter.child(
                            Scrollbar::vertical(&self.scroll)
                                .mode(ScrollbarMode::Always)
                                .viewport_from_layout(),
                        )
                    }),
            )
            .into_any_element()
    }
}

impl EventEmitter<QueueViewEvent> for QueueView {}

impl Render for QueueView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.render_queue(window, cx)
    }
}

struct CachedRows {
    key: QueueSourceKey,
    measurement: RowMeasurementKey,
    list_width: Pixels,
    rows: Rc<Vec<FileRow>>,
    sizes: Rc<Vec<gpui_kit::Size<Pixels>>>,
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

fn measurement_key(text_width: Pixels, window: &Window) -> RowMeasurementKey {
    let text_style = window.text_style();
    RowMeasurementKey {
        text_width_bits: text_width.as_f32().to_bits(),
        font_size_bits: text_style
            .font_size
            .to_pixels(window.rem_size())
            .as_f32()
            .to_bits(),
        line_height_bits: window.line_height().as_f32().to_bits(),
        scale_factor_bits: window.scale_factor().to_bits(),
        font_style: format!("{:?};{:?}", text_style.font(), text_style.white_space),
        line_clamp: text_style.line_clamp,
    }
}

fn render_file_filter(
    file_filter: Option<Entity<InputState>>,
    filter_text: String,
    disabled: bool,
    cx: &mut Context<QueueView>,
) -> AnyElement {
    let Some(file_filter) = file_filter else {
        return div().flex_1().min_w(px(0.)).into_any_element();
    };
    let value_is_empty = filter_text.is_empty();
    let background = if value_is_empty {
        cx.theme().background
    } else {
        cx.theme().primary.opacity(0.12)
    };
    let border = if value_is_empty {
        cx.theme().input
    } else {
        cx.theme().primary.opacity(0.55)
    };
    div()
        .id("file-filter-field")
        .flex()
        .flex_1()
        .min_w(px(0.))
        .h(px(28.))
        .items_center()
        .px_2()
        .rounded_sm()
        .border_1()
        .border_color(border)
        .bg(background)
        .child(
            Input::new(&file_filter)
                .id("file-filter")
                .aria_label("Filter files")
                .appearance(false)
                .focus_bordered(false)
                .disabled(disabled)
                .flex_1()
                .min_w(px(0.)),
        )
        .into_any_element()
}

fn render_queue_header(
    total: usize,
    file_filter_field: AnyElement,
    status_filter_field: AnyElement,
    cx: &mut Context<QueueView>,
) -> Option<AnyElement> {
    if total == 0 {
        return None;
    }
    // Header and rows share padding, column widths and inter-column spacing.
    let headers = div()
        .h(px(20.))
        .flex()
        .items_center()
        .gap(px(FILE_COLUMN_GAP))
        .child(div().flex_1().min_w_0().child(tr("File")))
        .child(queue_column(FILE_STATUS_COLUMN_WIDTH).child(tr("Status")))
        .child(
            queue_column(FILE_RESULT_COLUMN_WIDTH)
                .text_right()
                .child(tr("Size / Time")),
        )
        .child(
            queue_column(FILE_LOG_COLUMN_WIDTH)
                .text_center()
                .child(tr("Log")),
        );
    let filters = div()
        .h(px(28.))
        .flex()
        .items_center()
        .gap(px(FILE_COLUMN_GAP))
        .child(div().flex_1().min_w_0().child(file_filter_field))
        .child(queue_column(FILE_STATUS_COLUMN_WIDTH).child(status_filter_field))
        .child(queue_column(FILE_RESULT_COLUMN_WIDTH))
        .child(queue_column(FILE_LOG_COLUMN_WIDTH));
    Some(
        div()
            .id("queue-header")
            .w_full()
            .flex()
            .px(px(1.))
            .bg(cx.theme().muted)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .gap_1()
                    .px_2()
                    .py_1()
                    .child(headers)
                    .child(filters),
            )
            .child(queue_column(QUEUE_SCROLLBAR_GUTTER_WIDTH))
            .into_any_element(),
    )
}

fn queue_column(width: f32) -> gpui_kit::Div {
    div().w(px(width)).flex_shrink_0()
}
fn render_file_row(row: &FileRow, list_tab_id: Uuid, cx: &mut Context<QueueView>) -> AnyElement {
    let file_id = row.file_id;
    let path = row.path.clone();
    let tooltip_path = row.tooltip_path.clone();
    let status = row.status.clone();
    let status_color = match row.status_type {
        FileStatus::Completed => Tag::success(),
        FileStatus::Error => Tag::danger(),
        FileStatus::Skipped => Tag::secondary(),
        FileStatus::Pending => Tag::secondary(),
        FileStatus::Running => Tag::info(),
        FileStatus::Cancelled => Tag::warning(),
    };
    let status_tag = status_color
        .outline()
        .small()
        .text_size(rems(0.8125))
        .px_2()
        .child(status);
    let log_enabled = row.log_enabled;
    let row_bg = if row.selected {
        cx.theme().primary.opacity(0.13)
    } else {
        cx.theme().background
    };
    let row_foreground = cx.theme().foreground;
    let row_hover = if row.selected {
        cx.theme().primary.opacity(0.24)
    } else {
        cx.theme().list_hover
    };
    div()
        .id(format!("file-row-{file_id}"))
        .w_full()
        .h(row.height)
        .flex()
        .items_center()
        .gap(px(FILE_COLUMN_GAP))
        .px_2()
        .bg(row_bg)
        .text_color(row_foreground)
        .hover(move |style| style.bg(row_hover))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                cx.stop_propagation();
                if this
                    .model
                    .as_ref()
                    .is_some_and(|model| model.file_filter_disabled)
                {
                    return;
                }
                cx.emit(QueueViewEvent::FileClicked {
                    tab_id: list_tab_id,
                    file_id,
                    control: event.modifiers.control,
                    shift: event.modifiers.shift,
                });
                this.focus.focus(window, cx);
            }),
        )
        .child(
            div()
                .id(format!("file-name-{file_id}"))
                .flex_1()
                .min_w(px(0.))
                .py_1()
                .whitespace_normal()
                .child(path)
                .tooltip(move |window, cx| Tooltip::new(tooltip_path.clone()).build(window, cx)),
        )
        .child(
            div()
                .w(px(FILE_STATUS_COLUMN_WIDTH))
                .flex_shrink_0()
                .flex()
                .justify_start()
                .overflow_hidden()
                .child(match &row.running_progress {
                    Some(progress) => progress.clone().into_any_element(),
                    None => status_tag.into_any_element(),
                }),
        )
        .child(render_result_cell(row))
        .child(
            queue_column(FILE_LOG_COLUMN_WIDTH)
                .flex()
                .justify_center()
                .child(
                    Button::new(format!("file-log-{file_id}"))
                        .w(px(32.))
                        .h(px(32.))
                        .accessibility_label("View File Log")
                        .tooltip(tr("View File Log"))
                        .icon(Icon::new(LucideIcon::FileText))
                        .outline()
                        .disabled(!log_enabled)
                        .on_click(cx.listener(move |_, _, _, cx| {
                            cx.emit(QueueViewEvent::OpenFileLog {
                                tab_id: list_tab_id,
                                file_id,
                            });
                        })),
                ),
        )
        .into_any_element()
}

fn result_text(size: &str, time: &str) -> String {
    if time.is_empty() {
        size.to_owned()
    } else {
        format!("{size}{}{time}", progress::SUMMARY_SEPARATOR)
    }
}

fn render_result_cell(row: &FileRow) -> impl IntoElement {
    let detail = result_text(&row.size_detail, &row.time_label);
    queue_column(FILE_RESULT_COLUMN_WIDTH)
        .id("file-result")
        .text_size(px(12.))
        .text_right()
        .truncate()
        .child(result_text(&row.size_label, &row.time_label))
        .tooltip(move |window, cx| Tooltip::new(detail.clone()).build(window, cx))
}

fn queue_list_width(window: &Window) -> Pixels {
    let root_padding = rems(0.75).to_pixels(window.rem_size()) * 2.0;
    (window.bounds().size.width - root_padding - px(2.) - px(QUEUE_SCROLLBAR_GUTTER_WIDTH))
        .max(px(1.))
}

fn file_name_column_width(list_width: Pixels, window: &Window) -> Pixels {
    let row_padding = rems(0.5).to_pixels(window.rem_size()) * 2.0;
    let inter_column_gaps = px(FILE_COLUMN_GAP * 3.);
    let fixed_columns =
        px(FILE_STATUS_COLUMN_WIDTH + FILE_RESULT_COLUMN_WIDTH + FILE_LOG_COLUMN_WIDTH);
    (list_width - row_padding - inter_column_gaps - fixed_columns).max(px(1.))
}

fn measure_file_name_height(
    text: &str,
    width: Pixels,
    font_size: Pixels,
    line_height: Pixels,
    text_style: &gpui_kit::TextStyle,
    window: &Window,
) -> Pixels {
    let run = text_style.to_run(text.len());
    let wrapped_lines = window
        .text_system()
        .shape_text(
            text.to_owned().into(),
            font_size,
            &[run],
            Some(width),
            text_style.line_clamp,
        )
        .unwrap_or_default();
    let content_height = wrapped_lines
        .iter()
        .map(|line| line.size(line_height).height)
        .fold(px(0.), |total, height| total + height);
    (content_height + rems(0.5).to_pixels(window.rem_size())).max(px(36.))
}

// Updating this entity repaints the badge without rebuilding or measuring the queue.
pub(super) struct RunningProgress {
    pub(super) entries: Option<(usize, usize)>,
}

impl Render for RunningProgress {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let label = self.entries.map_or_else(
            || status_text(FileStatus::Running),
            |(done, total)| format!("{done}/{total}"),
        );
        Tag::info()
            .outline()
            .small()
            .text_size(rems(0.8125))
            .px_2()
            .child(label)
    }
}

impl OptimizerApp {
    pub(super) fn render_queue(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        self.sync_queue_view(cx);
        self.queue_view.clone().into_any_element()
    }

    pub(super) fn sync_queue_view(&self, cx: &mut Context<Self>) {
        let selected_index = self.selected_index();
        let selected_tab = selected_index.map(|index| &self.tabs[index]);
        let key = QueueSourceKey {
            tab_id: selected_tab.map(|tab| tab.profile.id),
            revision: selected_tab.map_or(0, |tab| tab.revision),
            selection_revision: selected_tab.map_or(0, |tab| tab.selection.revision),
            filter: selected_tab.map_or_else(String::new, |tab| tab.file_filter_text.clone()),
            status_filter: selected_tab.and_then(|tab| tab.status_filter.clone()),
            language: self.config.lang.clone(),
            locked: self.active_job.is_some(),
        };
        if self.queue_view.read(cx).has_key(&key) {
            return;
        }
        let total = selected_tab.map_or(0, |tab| tab.files.len());
        let rows = selected_tab
            .map(|tab| {
                let tab_id = tab.profile.id;
                tab.visible_indices()
                    .into_iter()
                    .map(|original_index| {
                        let file = &tab.files[original_index];
                        let entry = self
                            .file_logs
                            .get(&(tab_id, file.id))
                            .map(|(entry, _, _)| entry)
                            .filter(|entry| entry.status == file.status);
                        let input = entry
                            .and_then(|entry| entry.input_bytes)
                            .unwrap_or(file.input_bytes);
                        let output = entry
                            .filter(|_| file.status == FileStatus::Completed)
                            .and_then(|entry| entry.output_bytes);
                        let (size_label, size_detail) = match output {
                            Some(output) => (
                                progress::compact_size_change(input, output),
                                progress::display_size_change(input, output),
                            ),
                            None => {
                                let size = progress::display_size(input);
                                (size.clone(), size)
                            }
                        };
                        let time_label = entry
                            .and_then(|entry| entry.duration_ms)
                            .map_or_else(String::new, progress::display_finished_time);
                        FileRow {
                            file_id: file.id,
                            path: display_file_name(&file.path),
                            tooltip_path: validation::display_path(&file.path),
                            status: file_status_text(file),
                            status_type: file.status,
                            running_progress: self
                                .active_job
                                .as_ref()
                                .filter(|job| {
                                    job.tab_id == tab_id && file.status == FileStatus::Running
                                })
                                .and_then(|job| {
                                    job.running_progress
                                        .get(file.path.to_string_lossy().as_ref())
                                })
                                .cloned(),
                            selected: tab.selection.selected.contains(&file.id),
                            log_enabled: self.has_file_log(tab_id, file.id),
                            size_label,
                            size_detail,
                            time_label,
                            height: px(36.),
                        }
                    })
                    .collect()
            })
            .unwrap_or_default();
        let model = QueueModel {
            key,
            total,
            rows,
            file_filter: selected_tab.map(|tab| tab.file_filter.clone()),
            file_filter_disabled: self.active_job.is_some(),
            status_options: status_select_options(selected_tab),
            status_select: self.status_filter_select.clone(),
        };
        self.queue_view
            .update(cx, |view, cx| view.set_model(model, cx));
    }

    pub(super) fn handle_queue_view_event(
        &mut self,
        event: QueueViewEvent,
        cx: &mut Context<Self>,
    ) {
        match event {
            QueueViewEvent::ViewClicked { tab_id } => {
                if self.active_job.is_none()
                    && let Some(tab) = self.tabs.iter_mut().find(|tab| tab.profile.id == tab_id)
                {
                    tab.selection.clear();
                    cx.notify();
                }
            }
            QueueViewEvent::FileClicked {
                tab_id,
                file_id,
                control,
                shift,
            } => {
                if self.active_job.is_some() {
                    return;
                }
                if let Some(tab) = self.tabs.iter_mut().find(|tab| tab.profile.id == tab_id)
                    && let Some(&original_index) = tab.file_index.get(&file_id)
                {
                    let visible = tab.visible_indices();
                    if visible.contains(&original_index) {
                        tab.selection
                            .click(&tab.files, &visible, original_index, control, shift);
                        cx.notify();
                    }
                }
            }
            QueueViewEvent::OpenFileLog { tab_id, file_id } => {
                if self
                    .tabs
                    .iter()
                    .any(|tab| tab.profile.id == tab_id && tab.file_index.contains_key(&file_id))
                {
                    self.log_dialog = Some((tab_id, Some(file_id)));
                    cx.notify();
                }
            }
        }
    }
}
