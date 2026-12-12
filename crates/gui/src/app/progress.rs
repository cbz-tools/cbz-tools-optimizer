use super::*;
use crate::job_log::JobResultCounts;
use gpui_kit::AnyElement;

pub(super) fn display_size(bytes: u64) -> String {
    const UNITS: [(&str, u64); 4] = [
        ("TB", 1 << 40),
        ("GB", 1 << 30),
        ("MB", 1 << 20),
        ("KB", 1 << 10),
    ];
    for (label, scale) in UNITS {
        if bytes >= scale {
            return format!("{:.2} {label}", bytes as f64 / scale as f64);
        }
    }
    format!("{bytes} B")
}

pub(super) fn display_size_change(input: u64, output: u64) -> String {
    let before = display_size(input);
    let after = display_size(output);
    let percent = if input == 0 {
        String::new()
    } else if input == output {
        " (0%)".to_owned()
    } else {
        let sign = if output > input { '+' } else { '-' };
        let magnitude = input.abs_diff(output) as f64 / input as f64 * 100.0;
        format!(" ({sign}{magnitude:.0}%)")
    };
    format!("{before} → {after}{percent}")
}

pub(super) fn compact_size_change(input: u64, output: u64) -> String {
    let before = display_size(input);
    let after = display_size(output);
    if let Some((number, unit)) = before.rsplit_once(' ')
        && let Some((_, after_unit)) = after.rsplit_once(' ')
        && unit == after_unit
    {
        format!("{number}→{after}")
    } else {
        format!("{before}→{after}")
    }
}

pub(super) fn display_finished_time(ms: u128) -> String {
    if ms < 1000 {
        return "<1s".to_owned();
    }
    let seconds = ms / 1000 + u128::from(ms % 1000 >= 500);
    cbz_tools_optimizer_core::format_elapsed(u64::try_from(seconds).unwrap_or(u64::MAX))
}

pub(super) const SUMMARY_SEPARATOR: &str = " | ";

const EXECUTION_BUTTON_WIDTH: f32 = 128.;
const EXECUTION_TOGGLE_BUTTON_WIDTH: f32 = 28.;
const EXECUTION_CONTROL_WIDTH: f32 = EXECUTION_BUTTON_WIDTH + EXECUTION_TOGGLE_BUTTON_WIDTH;
const EXECUTION_BUTTON_HEIGHT: f32 = 32.;

#[derive(Default, PartialEq, Eq)]
struct JobSummaryModel {
    statuses: Vec<FileStatus>,
    running: Option<RunningSummary>,
    finished: Option<FinishedSummary>,
}

#[derive(PartialEq, Eq)]
struct RunningSummary {
    completed: usize,
    total: usize,
    elapsed_seconds: u64,
}

#[derive(PartialEq, Eq)]
struct FinishedSummary {
    totals: Option<(u64, u64)>,
    duration_ms: u128,
    static_webp_dimension_limit_retained: usize,
}

#[derive(Default)]
pub(super) struct JobSummaryView {
    model: JobSummaryModel,
}

impl JobSummaryView {
    fn set_model(&mut self, model: JobSummaryModel, cx: &mut Context<Self>) {
        if self.model != model {
            self.model = model;
            cx.notify();
        }
    }
}

impl Render for JobSummaryView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut progress_area = div()
            .id("progress-summary-area")
            .w_full()
            .h(px(36.))
            .min_w_0()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .justify_center()
            .gap_1();
        let counts = JobResultCounts::from_statuses(self.model.statuses.iter().copied());
        let mut parts = counts.display_parts();
        for (label, status) in [("Run", FileStatus::Running), ("Wait", FileStatus::Pending)] {
            let count = self
                .model
                .statuses
                .iter()
                .filter(|&&value| value == status)
                .count();
            if count > 0 {
                parts.push(format!("{label}: {count}"));
            }
        }
        if let Some(job) = &self.model.running {
            let percent = job
                .completed
                .saturating_mul(100)
                .checked_div(job.total)
                .unwrap_or_default();
            parts.push(format!("{}/{} ({}%)", job.completed, job.total, percent));
            parts.push(format!(
                "Elapsed: {}:{:02}",
                job.elapsed_seconds / 60,
                job.elapsed_seconds % 60
            ));
        } else if let Some(summary) = &self.model.finished {
            if let Some((input_bytes, output_bytes)) =
                summary.totals.filter(|(input, _)| *input > 0)
            {
                let label = if output_bytes > input_bytes {
                    "Size increased"
                } else {
                    "Saved"
                };
                parts.push(format!(
                    "{label}: {}",
                    display_size_change(input_bytes, output_bytes)
                ));
            }
            parts.push(display_finished_time(summary.duration_ms));
        }
        let text = parts.join(SUMMARY_SEPARATOR);
        let tooltip = text.clone();
        progress_area = progress_area.child(
            div()
                .id("progress-summary-scroll")
                .w_full()
                .min_w_0()
                .overflow_x_scroll()
                .tooltip(move |window, cx| Tooltip::new(tooltip.clone()).build(window, cx))
                .child(div().whitespace_nowrap().text_sm().child(text)),
        );
        if let Some(count) = self
            .model
            .finished
            .as_ref()
            .map(|summary| summary.static_webp_dimension_limit_retained)
            .filter(|count| *count > 0)
        {
            let warning = tr(
                "Original images retained because static WebP encoding cannot exceed 16383 pixels on either axis: {count}",
            )
            .replace("{count}", &count.to_string());
            let tooltip = warning.clone();
            progress_area = progress_area.child(
                div()
                    .id("progress-webp-dimension-limit-warning")
                    .w_full()
                    .min_w_0()
                    .overflow_x_scroll()
                    .tooltip(move |window, cx| Tooltip::new(tooltip.clone()).build(window, cx))
                    .child(div().whitespace_nowrap().text_sm().child(warning)),
            );
        }
        if let Some(job) = &self.model.running {
            let fraction = if job.total == 0 {
                0.0
            } else {
                job.completed as f32 / job.total as f32
            };
            progress_area = progress_area.child(
                div()
                    .w_full()
                    .h(px(8.))
                    .flex_shrink_0()
                    .rounded_full()
                    .bg(cx.theme().muted)
                    .child(
                        div()
                            .h_full()
                            .w(relative(fraction))
                            .rounded_full()
                            .bg(cx.theme().primary),
                    ),
            );
        }
        progress_area
    }
}

struct ExecutionActionState {
    display_id: Option<Uuid>,
    visible_count: usize,
    selected_count: usize,
    selected_only: bool,
    can_start: bool,
    running: bool,
    stopping: bool,
}
impl OptimizerApp {
    pub(super) fn sync_job_summary(&self, cx: &mut Context<Self>) {
        let model = self
            .selected_index()
            .map(|index| {
                let tab = &self.tabs[index];
                let tab_id = tab.profile.id;
                let job = self.active_job.as_ref().filter(|job| job.tab_id == tab_id);
                let finished = self.completion_summaries.get(&tab_id);
                let statuses = if job.is_some() || finished.is_some() {
                    self.latest_log(tab_id)
                        .map(|log| log.files.iter().map(|file| file.status).collect())
                        .unwrap_or_default()
                } else {
                    tab.files.iter().map(|file| file.status).collect()
                };
                JobSummaryModel {
                    statuses,
                    running: job.map(|job| RunningSummary {
                        completed: job.completed,
                        total: job.total,
                        elapsed_seconds: job.started.elapsed().as_secs(),
                    }),
                    finished: finished.map(|summary| FinishedSummary {
                        totals: summary
                            .totals
                            .map(|totals| (totals.input_bytes, totals.output_bytes)),
                        duration_ms: summary.duration.as_millis(),
                        static_webp_dimension_limit_retained: summary
                            .static_webp_dimension_limit_retained,
                    }),
                }
            })
            .unwrap_or_default();
        self.job_summary
            .update(cx, |view, cx| view.set_model(model, cx));
    }

    pub(super) fn render_progress(
        &mut self,
        _window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.sync_job_summary(cx);
        let selected_id = self.selected_id();
        let selected_index = self.selected_index();
        let can_modify = self.active_job.is_none();
        let has_selected_files =
            selected_index.is_some_and(|index| !self.tabs[index].selection.selected.is_empty());
        let total_files = selected_index.map_or(0, |index| self.tabs[index].files.len());
        let running = self.active_job.is_some();
        let display_id = self
            .active_job
            .as_ref()
            .map(|job| job.tab_id)
            .or(selected_id);
        let visible_count =
            selected_index.map_or(0, |index| self.tabs[index].visible_indices().len());
        let selected_count =
            selected_index.map_or(0, |index| self.tabs[index].selected_visible_indices().len());
        let selected_only = selected_index.is_some_and(|index| self.tabs[index].run_selected_only);
        let can_start = self.can_start() && (!selected_only || selected_count > 0);
        let stopping = self
            .active_job
            .as_ref()
            .is_some_and(|job| job.stop.load(Ordering::Relaxed));
        let mut panel = div()
            .id("progress-panel")
            .w_full()
            .p_3()
            .border_1()
            .border_color(cx.theme().border)
            .rounded_lg()
            .flex()
            .flex_col()
            .gap_2()
            .flex_shrink_0()
            .child(self.job_summary.clone().into_any_element());
        let file_actions =
            self.render_file_actions(can_modify, selected_id, has_selected_files, total_files, cx);
        let execution_actions = self.render_execution_actions(
            ExecutionActionState {
                display_id,
                visible_count,
                selected_count,
                selected_only,
                can_start,
                running,
                stopping,
            },
            cx,
        );
        panel = panel.child(
            div()
                .id("progress-actions")
                .overflow_x_scroll()
                .w_full()
                .min_w_0()
                .flex()
                .items_center()
                .gap_2()
                .child(file_actions)
                .child(div().flex_1())
                .child(execution_actions),
        );
        panel.into_any_element()
    }

    fn render_file_actions(
        &self,
        can_modify: bool,
        selected_id: Option<Uuid>,
        has_selected_files: bool,
        total_files: usize,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        div()
            .flex()
            .items_center()
            .gap_2()
            .flex_shrink_0()
            .child(
                Button::new("file-add")
                    .tooltip(tr("Add files to the queue"))
                    .icon(Icon::new(LucideIcon::FilePlus))
                    .label(tr("Add Files"))
                    .disabled(!can_modify || selected_id.is_none())
                    .on_click(cx.listener(|this, _, window, cx| {
                        if let Some(id) = this.selected_id() {
                            this.pick_files(id, window, cx);
                        }
                    })),
            )
            .child(
                Button::new("folder-add")
                    .tooltip(tr("Add files from a folder"))
                    .icon(Icon::new(LucideIcon::FolderPlus))
                    .label(tr("Add Folder"))
                    .disabled(!can_modify || selected_id.is_none())
                    .on_click(cx.listener(|this, _, window, cx| {
                        if let Some(id) = this.selected_id() {
                            this.pick_folder(id, window, cx);
                        }
                    })),
            )
            .child(
                Button::new("remove-files")
                    .tooltip(tr("Remove selected queue items"))
                    .icon(Icon::new(LucideIcon::Trash))
                    .label(tr("Remove"))
                    .disabled(!can_modify || !has_selected_files)
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(id) = this.selected_id() {
                            this.remove_selected(id);
                            cx.notify();
                        }
                    })),
            )
            .child(
                Button::new("clear-files")
                    .tooltip(tr("Clear the queue"))
                    .icon(Icon::new(LucideIcon::X))
                    .label(tr("Clear"))
                    .disabled(!can_modify || total_files == 0)
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(id) = this.selected_id() {
                            this.clear_files(id);
                            cx.notify();
                        }
                    })),
            )
            .into_any_element()
    }

    fn render_execution_actions(
        &self,
        state: ExecutionActionState,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let ExecutionActionState {
            display_id,
            visible_count,
            selected_count,
            selected_only,
            can_start,
            running,
            stopping,
        } = state;
        let job_log_button = Button::new("job-log")
            .tooltip(tr("View the latest job log"))
            .outline()
            .icon(Icon::new(LucideIcon::ScrollText))
            .accessibility_label("Job Log")
            .disabled(display_id.is_none_or(|id| self.latest_log(id).is_none()))
            .on_click(cx.listener(|this, _, _, cx| {
                let id = this
                    .active_job
                    .as_ref()
                    .map(|job| job.tab_id)
                    .or_else(|| this.selected_id());
                if let Some(id) = id {
                    this.history_job_id = None;
                    this.log_dialog = Some((id, None));
                    cx.notify();
                }
            }));
        let mut actions = div()
            .flex()
            .items_center()
            .gap_2()
            .flex_shrink_0()
            .child(job_log_button);
        let radius = cx.theme().radius;
        let divider = cx.theme().button_primary_foreground.opacity(0.35);
        let action_button = if running {
            Button::new("stop")
                .tooltip(tr("Stop the running batch"))
                .danger()
                .icon(Icon::new(LucideIcon::Square))
                .label(tr("Stop"))
                .w(px(EXECUTION_BUTTON_WIDTH))
                .h(px(EXECUTION_BUTTON_HEIGHT))
                .accessibility_label("Stop")
                .disabled(stopping)
                .rounded_tl(radius)
                .rounded_tr(px(0.))
                .rounded_bl(radius)
                .rounded_br(px(0.))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.stop_job();
                    cx.notify();
                }))
        } else {
            let count = if selected_only {
                selected_count
            } else {
                visible_count
            };
            let tooltip = if selected_only {
                format!("Run selected {}", format_file_count(count))
            } else {
                format!("Run {}", format_file_count(count))
            };
            let label = if selected_only {
                format!("{} ({count})", tr("Selected"))
            } else {
                format!("{} ({count})", tr("All"))
            };
            let accessibility_label = if selected_only {
                "Run selected visible files"
            } else {
                "Run all visible files"
            };
            Button::new("start")
                .tooltip(tooltip)
                .primary()
                .icon(Icon::new(LucideIcon::Play))
                .label(label)
                .w(px(EXECUTION_BUTTON_WIDTH))
                .h(px(EXECUTION_BUTTON_HEIGHT))
                .accessibility_label(accessibility_label)
                .disabled(!can_start)
                .rounded_tl(radius)
                .rounded_tr(px(0.))
                .rounded_bl(radius)
                .rounded_br(px(0.))
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(index) = this.selected_index() {
                        let id = this.tabs[index].profile.id;
                        let target = if this.tabs[index].run_selected_only {
                            JobTarget::SelectedVisible
                        } else {
                            JobTarget::AllVisible
                        };
                        this.start_job(id, target, cx);
                    }
                }))
        };

        let toggle_button = Button::new("execution-target-toggle")
            .tooltip(if selected_only {
                "Switch to all visible files"
            } else {
                "Switch to selected visible files"
            })
            .primary()
            .icon(Icon::new(LucideIcon::RefreshCw))
            .w(px(EXECUTION_TOGGLE_BUTTON_WIDTH))
            .h(px(EXECUTION_BUTTON_HEIGHT))
            .accessibility_label(if selected_only {
                "Switch to all visible files"
            } else {
                "Switch to selected visible files"
            })
            .toggled(selected_only)
            .disabled(running)
            .rounded_tl(px(0.))
            .rounded_tr(radius)
            .rounded_bl(px(0.))
            .rounded_br(radius)
            .border_l_1()
            .border_color(divider)
            .on_click(cx.listener(|this, _, _, cx| {
                if this.active_job.is_none()
                    && let Some(index) = this.selected_index()
                {
                    this.tabs[index].run_selected_only = !this.tabs[index].run_selected_only;
                    cx.notify();
                }
            }));
        actions = actions.child(
            div()
                .id("execution-split-button")
                .flex()
                .w(px(EXECUTION_CONTROL_WIDTH))
                .h(px(EXECUTION_BUTTON_HEIGHT))
                .flex_shrink_0()
                .child(action_button)
                .child(toggle_button),
        );
        actions.into_any_element()
    }
}
