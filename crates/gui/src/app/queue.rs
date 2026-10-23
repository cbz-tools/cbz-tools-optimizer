use super::*;
use gpui_kit::AnyElement;

const STATUS_FILTER_MENU_WIDTH: f32 = 160.;

pub(super) struct CachedRows {
    tab_id: Uuid,
    revision: u64,
    selection_revision: u64,
    filter: String,
    status_filter: Option<String>,
    language: String,
    key: RowMeasurementKey,
    list_width: Pixels,
    rows: Rc<Vec<FileRow>>,
    sizes: Rc<Vec<gpui_kit::Size<Pixels>>>,
    status_options: Vec<String>,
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

impl OptimizerApp {
    pub(super) fn render_queue(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let selected_index = self.selected_index();
        let selected_id = selected_index.map(|index| self.tabs[index].profile.id);
        let total = selected_index.map_or(0, |index| self.tabs[index].files.len());
        let file_filter_field = self.render_file_filter(selected_index, cx);
        let list_width = queue_list_width(window);
        let text_width = file_name_column_width(list_width, window);
        let list_tab_id = selected_id.unwrap_or_default();
        let key = measurement_key(text_width, window);
        let reusable = self.cached_rows.as_ref().is_some_and(|cache| {
            selected_index.is_some_and(|i| {
                let tab = &self.tabs[i];
                cache.tab_id == list_tab_id
                    && cache.revision == tab.revision
                    && cache.selection_revision == tab.selection.revision
                    && cache.filter == tab.file_filter_text
                    && cache.status_filter == tab.status_filter
                    && cache.language == self.config.lang
                    && cache.key == key
                    && cache.list_width == list_width
            })
        });
        if !reusable {
            let rows = self.build_visible_rows(selected_index);
            let rows = self.measure_visible_rows(rows, list_tab_id, text_width, window);
            let sizes = Rc::new(
                rows.iter()
                    .map(|row| size(list_width, row.height))
                    .collect(),
            );
            self.cached_rows = Some(CachedRows {
                tab_id: list_tab_id,
                revision: selected_index.map_or(0, |i| self.tabs[i].revision),
                selection_revision: selected_index.map_or(0, |i| self.tabs[i].selection.revision),
                filter: selected_index
                    .map_or_else(String::new, |i| self.tabs[i].file_filter_text.clone()),
                status_filter: selected_index.and_then(|i| self.tabs[i].status_filter.clone()),
                language: self.config.lang.clone(),
                key,
                list_width,
                rows: Rc::new(rows),
                sizes,
                status_options: status_select_options(selected_index.map(|i| &self.tabs[i])),
            });
        }
        let cache = self.cached_rows.as_ref().expect("queue rows cached");
        let rows = Rc::clone(&cache.rows);
        let sizes = Rc::clone(&cache.sizes);
        let shown = rows.len();
        let status_filter_field =
            self.render_status_filter(selected_index, selected_id, window, cx);
        let list = self.render_file_list(rows, sizes, list_tab_id, cx);

        let mut queue = div()
            .id("queue")
            .flex()
            .flex_col()
            .gap_2()
            .flex_1()
            .min_h_0();
        if let Some(header) =
            self.render_queue_header(total, file_filter_field, status_filter_field, cx)
        {
            queue = queue.child(header);
        }
        queue.child(self.render_queue_viewport(list, shown, total, list_tab_id, cx))
    }

    fn render_status_filter(
        &mut self,
        selected_index: Option<usize>,
        selected_id: Option<Uuid>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let filter = selected_index.and_then(|index| self.tabs[index].status_filter.clone());
        let select_options = self
            .cached_rows
            .as_ref()
            .map(|cache| cache.status_options.clone())
            .unwrap_or_else(|| vec!["ALL".into()]);
        let select_value = filter.clone().unwrap_or_else(|| "ALL".to_owned());
        if self.status_filter_select_options != select_options
            || self.status_filter_select_tab != selected_id
            || self.status_filter_select_value != select_value
        {
            self.status_filter_select.update(cx, |state, cx| {
                state.set_items(SearchableVec::new(select_options.clone()), window, cx);
                state.set_selected_value(&select_value, window, cx);
            });
            self.status_filter_select_options = select_options;
            self.status_filter_select_tab = selected_id;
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
                Select::new(&self.status_filter_select)
                    .id("status-filter")
                    .w_full()
                    .h(px(28.))
                    .menu_width(px(STATUS_FILTER_MENU_WIDTH))
                    .accessibility_label("Filter by status"),
            )
            .into_any_element()
    }

    fn render_file_filter(
        &self,
        selected_index: Option<usize>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(index) = selected_index else {
            return div().flex_1().min_w(px(0.)).into_any_element();
        };
        let tab = &self.tabs[index];
        let background = if tab.file_filter_text.is_empty() {
            cx.theme().background
        } else {
            cx.theme().primary.opacity(0.12)
        };
        let border = if tab.file_filter_text.is_empty() {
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
                Input::new(&tab.file_filter)
                    .id("file-filter")
                    .aria_label("Filter files")
                    .appearance(false)
                    .focus_bordered(false)
                    .disabled(self.active_job.is_some())
                    .flex_1()
                    .min_w(px(0.)),
            )
            .into_any_element()
    }

    fn build_visible_rows(&self, selected_index: Option<usize>) -> Vec<FileRow> {
        let Some(index) = selected_index else {
            return Vec::new();
        };
        let tab = &self.tabs[index];
        let tab_id = tab.profile.id;
        tab.visible_indices()
            .into_iter()
            .map(|original_index| {
                let file = &tab.files[original_index];
                FileRow {
                    file_id: file.id,
                    original_index,
                    path: display_file_name(&file.path),
                    tooltip_path: validation::display_path(&file.path),
                    status: file_status_text(file),
                    status_type: file.status,
                    running_progress: self
                        .active_job
                        .as_ref()
                        .filter(|job| job.tab_id == tab_id && file.status == FileStatus::Running)
                        .and_then(|job| {
                            job.running_progress
                                .get(file.path.to_string_lossy().as_ref())
                        })
                        .cloned(),
                    selected: tab.selection.selected.contains(&file.id),
                    log_enabled: self.has_file_log(tab_id, file.id),
                    height: px(36.),
                }
            })
            .collect()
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
            let content_position = (-self.queue_scroll.offset().y).max(px(0.));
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
            self.queue_scroll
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
        .track_scroll(&self.queue_scroll)
        .into_any_element()
    }

    fn render_queue_header(
        &self,
        total: usize,
        file_filter_field: AnyElement,
        status_filter_field: AnyElement,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if total == 0 {
            return None;
        }
        Some(
            div()
                .id("queue-header")
                .w_full()
                .flex()
                .flex_col()
                .gap_1()
                .py_1()
                .pl_2()
                .pr_0()
                .bg(cx.theme().muted)
                .child(
                    div()
                        .w_full()
                        .h(px(20.))
                        .flex()
                        .items_center()
                        .child(div().flex_1().min_w(px(0.)).mr_3().child(tr("File")))
                        .child(
                            div()
                                .w(px(FILE_STATUS_COLUMN_WIDTH))
                                .flex_shrink_0()
                                .mr_3()
                                .child(tr("Status")),
                        )
                        .child(
                            div()
                                .w(px(FILE_LOG_COLUMN_WIDTH))
                                .flex_shrink_0()
                                .mr_2()
                                .child(tr("Log")),
                        )
                        .child(div().w(px(QUEUE_SCROLLBAR_GUTTER_WIDTH)).flex_shrink_0()),
                )
                .child(
                    div()
                        .w_full()
                        .h(px(28.))
                        .flex()
                        .items_center()
                        .child(div().flex_1().min_w(px(0.)).mr_3().child(file_filter_field))
                        .child(
                            div()
                                .w(px(FILE_STATUS_COLUMN_WIDTH))
                                .flex_shrink_0()
                                .mr_3()
                                .child(status_filter_field),
                        )
                        .child(div().w(px(FILE_LOG_COLUMN_WIDTH)).flex_shrink_0().mr_2())
                        .child(div().w(px(QUEUE_SCROLLBAR_GUTTER_WIDTH)).flex_shrink_0()),
                )
                .into_any_element(),
        )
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
                    if this.active_job.is_none() {
                        if let Some(tab) = this
                            .tabs
                            .iter_mut()
                            .find(|tab| tab.profile.id == list_tab_id)
                        {
                            tab.selection.clear();
                        }
                        this.queue_focus.focus(window, cx);
                        cx.notify();
                    }
                }),
            )
            .track_focus(&self.queue_focus)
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
                            Scrollbar::vertical(&self.queue_scroll)
                                .mode(ScrollbarMode::Always)
                                .viewport_from_layout(),
                        )
                    }),
            )
            .into_any_element()
    }
}

fn render_file_row(row: &FileRow, list_tab_id: Uuid, cx: &mut Context<OptimizerApp>) -> AnyElement {
    let file_id = row.file_id;
    let original_index = row.original_index;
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
        .gap_3()
        .px_2()
        .bg(row_bg)
        .text_color(row_foreground)
        .hover(move |style| style.bg(row_hover))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                cx.stop_propagation();
                if this.active_job.is_some() {
                    return;
                }
                if let Some(tab) = this
                    .tabs
                    .iter_mut()
                    .find(|tab| tab.profile.id == list_tab_id)
                {
                    let visible = tab.visible_indices();
                    tab.selection.click(
                        &tab.files,
                        &visible,
                        original_index,
                        event.modifiers.control,
                        event.modifiers.shift,
                    );
                }
                this.queue_focus.focus(window, cx);
                cx.notify();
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
        .child(
            div()
                .w(px(FILE_LOG_COLUMN_WIDTH))
                .flex_shrink_0()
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
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.log_dialog = Some((list_tab_id, Some(file_id)));
                            cx.notify();
                        })),
                ),
        )
        .into_any_element()
}

fn queue_list_width(window: &Window) -> Pixels {
    let root_padding = rems(0.75).to_pixels(window.rem_size()) * 2.0;
    (window.bounds().size.width - root_padding - px(2.) - px(QUEUE_SCROLLBAR_GUTTER_WIDTH))
        .max(px(1.))
}

fn file_name_column_width(list_width: Pixels, window: &Window) -> Pixels {
    let row_padding = rems(0.5).to_pixels(window.rem_size()) * 2.0;
    let inter_column_gaps = rems(0.75).to_pixels(window.rem_size()) * 2.0;
    let status_margin = rems(0.75).to_pixels(window.rem_size());
    let log_margin = rems(0.5).to_pixels(window.rem_size());
    let fixed_columns = px(FILE_STATUS_COLUMN_WIDTH) + px(FILE_LOG_COLUMN_WIDTH);
    (list_width - row_padding - inter_column_gaps - status_margin - log_margin - fixed_columns)
        .max(px(1.))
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
