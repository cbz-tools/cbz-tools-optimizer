use super::*;
use crate::profile::{ProfileSettings, parse_size_preset};
use gpui_kit::base::Selectable;
use gpui_kit::component::slider::{Slider, SliderEvent, SliderState, SliderValue};
use gpui_kit::{AnyElement, Subscription};

pub(super) struct QualitySlider {
    state: Entity<SliderState>,
    _subscriptions: [Subscription; 2],
}

impl QualitySlider {
    pub(super) fn new(
        input: &Entity<InputState>,
        value: u8,
        window: &Window,
        cx: &mut Context<OptimizerApp>,
    ) -> Self {
        let state = cx.new(|_| {
            SliderState::new()
                .min(1.)
                .max(100.)
                .step(1.)
                .default_value(f32::from(value.clamp(1, 100)))
        });
        let target = input.downgrade();
        let slider_to_input = cx.subscribe_in(
            &state,
            window,
            move |_, _, event: &SliderEvent, window, cx| {
                if let SliderEvent::Change(SliderValue::Single(value)) = event
                    && let Some(input) = target.upgrade()
                {
                    let value = (*value as u8).to_string();
                    if input.read(cx).value().as_str() != value {
                        input.update(cx, |input, cx| input.set_value(value, window, cx));
                    }
                }
            },
        );
        let target = state.downgrade();
        let input_to_slider = cx.subscribe_in(
            input,
            window,
            move |_, input, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::Change)
                    && let Ok(value) = input.read(cx).value().as_str().parse::<u8>()
                    && (1..=100).contains(&value)
                    && let Some(slider) = target.upgrade()
                {
                    let value = f32::from(value);
                    if slider.read(cx).value() != SliderValue::Single(value) {
                        slider.update(cx, |slider, cx| slider.set_value(value, window, cx));
                    }
                }
            },
        );
        Self {
            state,
            _subscriptions: [slider_to_input, input_to_slider],
        }
    }
}

struct Field {
    key: &'static str,
    label: &'static str,
    choices: &'static [&'static str],
}

const FIELDS: &[Field] = &[
    Field {
        key: "preset",
        label: "Image size preset",
        choices: &[
            "hd", "full-hd", "four-k", "ipad", "ipad-air", "ipad-pro", "kindle", "custom",
        ],
    },
    Field {
        key: "max_width",
        label: "Maximum width (px)",
        choices: &[],
    },
    Field {
        key: "max_height",
        label: "Maximum height (px)",
        choices: &[],
    },
    Field {
        key: "output_format",
        label: "Output format",
        choices: &["jpeg", "png", "webp", "avif", "jxl", "original"],
    },
    Field {
        key: "jpeg_quality",
        label: "Quality (1–100)",
        choices: &[],
    },
    Field {
        key: "convert_only",
        label: "Mode",
        choices: &["false", "true"],
    },
    Field {
        key: "resize_filter",
        label: "Resize filter",
        choices: &["bilinear", "catmull-rom", "lanczos3"],
    },
    Field {
        key: "animated_webp_filter",
        label: "Animated WebP resize filter",
        choices: &["bilinear", "catmull-rom", "lanczos3"],
    },
    Field {
        key: "animated_webp_keyframes",
        label: "Animated WebP keyframes",
        choices: &["disabled", "bounded"],
    },
    Field {
        key: "animated_webp_kmin",
        label: "Keyframe minimum",
        choices: &[],
    },
    Field {
        key: "animated_webp_kmax",
        label: "Keyframe maximum",
        choices: &[],
    },
    Field {
        key: "animated_webp_output_policy",
        label: "Animated WebP output policy",
        choices: &["keep-original-if-larger", "always-use-encoded"],
    },
    Field {
        key: "output_dir",
        label: "Output directory (empty = input)",
        choices: &[],
    },
    Field {
        key: "suffix",
        label: "Output suffix",
        choices: &[],
    },
    Field {
        key: "overwrite_mode",
        label: "Existing output",
        choices: &["skip", "rename", "overwrite"],
    },
    Field {
        key: "threads",
        label: "Threads (0 = automatic)",
        choices: &[],
    },
    Field {
        key: "log_mode",
        label: "Log mode",
        choices: &["silent", "cli", "file", "both"],
    },
];

pub(super) fn make_fields(
    settings: &ProfileSettings,
    window: &mut Window,
    cx: &mut Context<OptimizerApp>,
) -> HashMap<&'static str, Entity<InputState>> {
    let value = serde_json::to_value(settings).expect("settings serialize");
    FIELDS
        .iter()
        .map(|field| {
            let text = value[field.key]
                .as_str()
                .map(str::to_owned)
                .unwrap_or_else(|| value[field.key].to_string());
            (
                field.key,
                cx.new(|cx| {
                    let mut state = InputState::new(window, cx);
                    state.set_value(text, window, cx);
                    state
                }),
            )
        })
        .collect()
}

pub(super) fn read_fields(tab: &TabState, cx: &gpui_kit::App) -> Result<ProfileSettings, String> {
    let mut value = serde_json::to_value(&tab.draft).map_err(|e| e.to_string())?;
    for field in FIELDS {
        let text = tab.fields[field.key].read(cx).value().to_string();
        value[field.key] = if value[field.key].is_string() {
            serde_json::Value::String(text)
        } else {
            serde_json::from_str(&text).map_err(|_| format!("Invalid value for {}", field.label))?
        };
    }
    let settings = serde_json::from_value(value).map_err(|e| format!("Invalid settings: {e}"))?;
    crate::validation::validate_settings(&settings)?;
    Ok(settings)
}

impl OptimizerApp {
    pub(super) fn render_settings(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(index) = self.selected_index() else {
            return div().child(tr("Use + to add a tab.")).into_any_element();
        };
        let tab = &self.tabs[index];
        let id = tab.profile.id;
        if !tab.settings_expanded {
            let settings = &tab.profile.settings;
            let name = if tab.profile.display_name.trim().is_empty() {
                "Optimize".to_owned()
            } else {
                tab.profile.display_name.clone()
            };
            let preset = if settings.convert_only {
                tr("Convert Only")
            } else {
                display_preset(&settings.preset)
            };
            let mut output_format = settings.output_format.to_ascii_uppercase();
            if settings.output_format == "jpeg"
                || (settings.output_format == "original" && !settings.convert_only)
            {
                output_format.push_str(&format!(" Q{}", settings.jpeg_quality));
            }
            let hover_background = cx.theme().primary.opacity(0.06);
            let hover_border = cx.theme().primary.opacity(0.45);
            return div()
                .id("settings")
                .flex()
                .flex_col()
                .gap_2()
                .w_full()
                .p_3()
                .border_1()
                .border_color(cx.theme().border)
                .rounded_lg()
                .bg(cx.theme().muted)
                .child(
                    Button::new("settings-toggle")
                        .outline()
                        .w_full()
                        .justify_start()
                        .gap_2()
                        .px_3()
                        .py_2()
                        .border_1()
                        .border_color(cx.theme().muted_foreground.opacity(0.45))
                        .rounded_md()
                        .bg(cx.theme().secondary)
                        .hover(move |style| style.bg(hover_background).border_color(hover_border))
                        .icon(Icon::new(LucideIcon::Settings2))
                        .child(
                            div()
                                .flex()
                                .flex_1()
                                .min_w(px(0.))
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .text_sm()
                                        .text_color(cx.theme().muted_foreground)
                                        .whitespace_nowrap()
                                        .child(tr("Settings")),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w(px(0.))
                                        .whitespace_nowrap()
                                        .text_ellipsis_middle()
                                        .child(name),
                                )
                                .child(
                                    div()
                                        .text_sm()
                                        .text_color(cx.theme().muted_foreground)
                                        .whitespace_nowrap()
                                        .child(preset),
                                )
                                .child(
                                    div()
                                        .text_sm()
                                        .text_color(cx.theme().muted_foreground)
                                        .whitespace_nowrap()
                                        .child(output_format),
                                ),
                        )
                        .child(Icon::new(LucideIcon::ChevronRight))
                        .tooltip(tr("Open Settings"))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.app_focus.focus(window, cx);
                            if let Some(tab) = this.tabs.iter_mut().find(|t| t.profile.id == id) {
                                tab.settings_expanded = true;
                            }
                            cx.notify();
                        })),
                )
                .into_any_element();
        }
        let locked = self.locked(id);
        let get = |key| tab.fields[key].read(cx).value().to_string();
        let convert_only = get("convert_only") == "true";
        let custom = get("preset") == "custom";
        let bounded = get("animated_webp_keyframes") == "bounded";
        let format = get("output_format");
        let mut fields = Vec::new();
        if tab.settings_category == SettingsCategory::General {
            fields.push(
                div()
                    .flex()
                    .gap_3()
                    .items_center()
                    .child(div().w(px(220.)).child(tr("Profile name")))
                    .child(Input::new(&tab.name).disabled(locked).flex_1())
                    .into_any_element(),
            );
        }
        for field in FIELDS {
            let category = match field.key {
                "animated_webp_filter"
                | "animated_webp_keyframes"
                | "animated_webp_kmin"
                | "animated_webp_kmax"
                | "animated_webp_output_policy" => SettingsCategory::AnimatedWebp,
                _ => SettingsCategory::General,
            };
            if category != tab.settings_category {
                continue;
            }
            let key = field.key;
            let disabled = locked
                || match key {
                    "preset" | "resize_filter" => convert_only,
                    "max_width" | "max_height" => convert_only || !custom,
                    "jpeg_quality" => {
                        !(format == "jpeg" || (format == "original" && !convert_only))
                    }
                    "animated_webp_kmin" | "animated_webp_kmax" => !bounded,
                    _ => false,
                };
            let mut row = div().flex().items_center().gap_3().child(
                div()
                    .w(px(220.))
                    .flex_shrink_0()
                    .text_sm()
                    .child(tr(field.label)),
            );
            if key == "jpeg_quality" {
                row = row.child(
                    div()
                        .flex()
                        .flex_1()
                        .min_w_0()
                        .items_center()
                        .gap_2()
                        .child(
                            Input::new(&tab.fields[key])
                                .id(key)
                                .aria_label(tr(field.label))
                                .disabled(disabled)
                                .w(px(60.))
                                .flex_shrink_0(),
                        )
                        .child(
                            Slider::new(&tab.quality_slider.state)
                                .flex_1()
                                .min_w_0()
                                .disabled(disabled)
                                .accessibility_label(tr(field.label)),
                        ),
                );
            } else if field.choices.is_empty() {
                row = row.child(
                    Input::new(&tab.fields[key])
                        .id(key)
                        .aria_label(field.label)
                        .disabled(disabled)
                        .flex_1(),
                );
                if key == "output_dir" {
                    row = row.child(
                        Button::new("browse-output")
                            .label(tr("Browse"))
                            .disabled(locked)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.prompt_paths(
                                    PathDialogPurpose::OutputDirectory(id),
                                    window,
                                    cx,
                                )
                            })),
                    );
                }
            } else {
                let current = get(key);
                let choices = div()
                    .id(key)
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .when(key == "preset", |row| row.overflow_x_scroll())
                    .when(key != "preset", |row| row.flex_wrap())
                    .gap_1()
                    .children(field.choices.iter().copied().map(|choice| {
                        let selected = choice == current;
                        let incompatible =
                            (key == "output_format" && choice == "jxl" && !convert_only)
                                || (key == "convert_only" && choice == "false" && format == "jxl");
                        let label = match key {
                            "output_format" if choice == "original" => "Original".to_owned(),
                            "output_format" => choice.to_ascii_uppercase(),
                            "preset" => display_preset(choice),
                            "convert_only" if choice == "true" => tr("Convert Only"),
                            "convert_only" => tr("Resize + Convert"),
                            _ => match choice {
                                "bilinear" => "Bilinear".to_owned(),
                                "catmull-rom" => "Catmull–Rom".to_owned(),
                                "lanczos3" => "Lanczos3".to_owned(),
                                "bounded" => tr("Bounded"),
                                "disabled" => tr("Off"),
                                "always-use-encoded" => tr("Use encoded output"),
                                "keep-original-if-larger" => {
                                    tr("Keep original if output is larger")
                                }
                                "skip" => tr("Skip"),
                                "overwrite" => tr("Overwrite"),
                                "rename" => tr("Rename"),
                                "cli" => tr("Console"),
                                "silent" => tr("Silent"),
                                "both" => tr("Console + File"),
                                "file" => tr("File"),
                                _ => tr(choice),
                            },
                        };
                        let button = Button::new(format!("settings-choice-{key}-{choice}"))
                            .small()
                            .flex_shrink_0()
                            .label(label)
                            .selected(selected)
                            .disabled(disabled || incompatible);
                        let button = if selected {
                            button.primary()
                        } else {
                            button.outline()
                        };
                        button
                            .tooltip(settings_choice_help(
                                key,
                                choice,
                                convert_only,
                                incompatible,
                            ))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                if let Some(tab) = this.tabs.iter_mut().find(|t| t.profile.id == id)
                                {
                                    tab.fields[key].update(cx, |state, cx| {
                                        state.set_value(choice, window, cx)
                                    });
                                }
                                cx.notify();
                            }))
                    }));
                row = row.child(choices);
            }
            fields.push(row.into_any_element());
        }
        if tab.settings_category == SettingsCategory::General {
            fields.push(
                div()
                    .flex()
                    .gap_3()
                    .items_center()
                    .child(
                        div()
                            .w(px(220.))
                            .flex_shrink_0()
                            .text_sm()
                            .child(tr("Keep job log history (20 jobs)")),
                    )
                    .child(
                        div()
                            .id("settings-log-history")
                            .flex()
                            .flex_1()
                            .min_w_0()
                            .flex_wrap()
                            .gap_1()
                            .children([false, true].into_iter().map(|keep| {
                                let selected = tab.draft_log_history == keep;
                                let button =
                                    Button::new(if keep { "history-on" } else { "history-off" })
                                        .label(tr(if keep { "On" } else { "Off" }))
                                        .small()
                                        .selected(selected)
                                        .disabled(locked);
                                let button = if selected {
                                    button.primary()
                                } else {
                                    button.outline()
                                };
                                button
                                    .tooltip(tr(if keep {
                                        "Keep the latest 20 job logs in history."
                                    } else {
                                        "Do not keep new job logs in history."
                                    }))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if let Some(tab) =
                                            this.tabs.iter_mut().find(|t| t.profile.id == id)
                                        {
                                            tab.draft_log_history = keep;
                                        }
                                        cx.notify();
                                    }))
                            })),
                    )
                    .into_any_element(),
            );
        }
        let selected_category = tab.settings_category;
        let category_tabs = ButtonGroup::new("settings-category-tabs")
            .outline()
            .compact()
            .child(
                Button::new("settings-category-general")
                    .label(tr("General"))
                    .selected(selected_category == SettingsCategory::General)
                    .when(selected_category == SettingsCategory::General, |button| {
                        button.underline()
                    }),
            )
            .child(
                Button::new("settings-category-animated-webp")
                    .label(tr("Animated WebP"))
                    .selected(selected_category == SettingsCategory::AnimatedWebp)
                    .when(
                        selected_category == SettingsCategory::AnimatedWebp,
                        |button| button.underline(),
                    ),
            )
            .on_click(cx.listener(move |this, selected: &Vec<usize>, _, cx| {
                if let Some(tab) = this.tabs.iter_mut().find(|tab| tab.profile.id == id) {
                    tab.settings_category = if selected.contains(&1) {
                        SettingsCategory::AnimatedWebp
                    } else {
                        SettingsCategory::General
                    };
                }
                cx.notify();
            }));
        div()
            .id("settings-mode")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .gap_3()
            .p_3()
            .border_1()
            .border_color(cx.theme().border)
            .rounded_lg()
            .bg(cx.theme().muted)
            .child(div().child(format!(
                "Optimization Settings — {}",
                tab.profile.display_name
            )))
            .child(category_tabs)
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .child(
                        div()
                            .id("settings-form-scroll")
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .min_h_0()
                            .gap_3()
                            .overflow_y_scroll()
                            .track_scroll(&self.settings_scroll)
                            .children(fields),
                    )
                    .child(
                        div()
                            .id("settings-scrollbar-gutter")
                            .relative()
                            .w(px(16.))
                            .flex_shrink_0()
                            .h_full()
                            .child(
                                Scrollbar::vertical(&self.settings_scroll)
                                    .mode(ScrollbarMode::Always)
                                    .viewport_from_layout(),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .child(
                        Button::new("settings-reset")
                            .label(tr("Reset to defaults"))
                            .disabled(locked)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                if let Some(index) =
                                    this.tabs.iter().position(|tab| tab.profile.id == id)
                                {
                                    let tab = &mut this.tabs[index];
                                    tab.draft = Default::default();
                                    tab.draft_log_history = false;
                                    tab.name.update(cx, |state, cx| {
                                        state.set_value(
                                            format!("Optimize {}", index + 1),
                                            window,
                                            cx,
                                        )
                                    });
                                    tab.replace_settings_fields(&tab.draft.clone(), window, cx);
                                }
                                cx.notify();
                            })),
                    )
                    .child(Button::new("settings-cancel").label(tr("Cancel")).on_click(
                        cx.listener(move |this, _, window, cx| {
                            this.cancel_settings(id, window, cx)
                        }),
                    ))
                    .child(
                        Button::new("settings-save")
                            .primary()
                            .icon(Icon::new(LucideIcon::Save))
                            .label(tr("Save"))
                            .disabled(locked)
                            .on_click(
                                cx.listener(move |this, _, _, cx| this.save_settings(id, cx)),
                            ),
                    ),
            )
            .into_any_element()
    }
}

fn settings_choice_help(key: &str, choice: &str, convert_only: bool, incompatible: bool) -> String {
    let help = match (key, choice) {
        ("preset", _) => {
            let mut help = if let Some((width, height)) = parse_size_preset(choice).dimensions() {
                tr("Maximum size: {width} × {height} px")
                    .replace("{width}", &width.to_string())
                    .replace("{height}", &height.to_string())
            } else {
                tr("Use the maximum width and height entered below.")
            };
            if convert_only {
                help.push(' ');
                help.push_str(&tr("Size settings are not used in Convert Only mode."));
            }
            return help;
        }
        ("output_format", "jpeg") => "Convert images to JPEG using the quality setting.",
        ("output_format", "png") => "Convert images to lossless PNG.",
        ("output_format", "webp") => "Convert images to WebP.",
        ("output_format", "avif") => "Convert images to AVIF.",
        ("output_format", "jxl") => {
            "Convert static images to lossless JPEG XL. Convert Only is required."
        }
        ("output_format", "original") => "Keep the source image format when supported.",
        ("convert_only", "false") if incompatible => {
            "Choose another output format to enable resizing."
        }
        ("convert_only", "false") => "Apply the size limit and convert to the selected format.",
        ("convert_only", "true") => "Convert to the selected format without resizing.",
        ("resize_filter" | "animated_webp_filter", "bilinear") => {
            "Fast resizing with a softer result."
        }
        ("resize_filter" | "animated_webp_filter", "catmull-rom") => {
            "A balanced filter with sharper edges than Bilinear."
        }
        ("resize_filter" | "animated_webp_filter", "lanczos3") => {
            "Preserve fine detail when resizing; can take longer."
        }
        ("animated_webp_keyframes", "bounded") => {
            "Control the minimum and maximum keyframe interval."
        }
        ("animated_webp_keyframes", "disabled") => "Do not enforce a keyframe interval.",
        ("animated_webp_output_policy", "always-use-encoded") => {
            "Use the encoded WebP even if it is larger."
        }
        ("animated_webp_output_policy", "keep-original-if-larger") => {
            "Keep the original if the encoded WebP is larger."
        }
        ("overwrite_mode", "skip") => "Skip conversion when the output file already exists.",
        ("overwrite_mode", "rename") => "Save under a new name; keep the existing output.",
        ("overwrite_mode", "overwrite") => {
            "Replace the existing output file if conversion succeeds."
        }
        ("log_mode", "silent") => "Do not output a log to the console or a file.",
        ("log_mode", "cli") => "Output the log to the console only.",
        ("log_mode", "file") => "Write the log to a file only.",
        ("log_mode", "both") => "Output the log to both the console and a file.",
        _ => choice,
    };
    tr(help)
}

fn display_preset(preset: &str) -> String {
    match preset {
        "ipad" => "iPad".to_owned(),
        "ipad-air" => "iPad Air".to_owned(),
        "ipad-pro" => "iPad Pro".to_owned(),
        "full-hd" => "Full HD".to_owned(),
        "four-k" => "4K".to_owned(),
        "hd" => "HD".to_owned(),
        "kindle" => "Kindle".to_owned(),
        "custom" => "Custom".to_owned(),
        other => other.to_owned(),
    }
}
