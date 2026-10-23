use super::*;
use crate::profile::ProfileSettings;
use gpui_kit::AnyElement;
use gpui_kit::base::Selectable;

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
            "full-hd", "hd", "four-k", "ipad-pro", "ipad-air", "ipad", "kindle", "custom",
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
        choices: &["jpeg", "original", "png", "webp", "avif"],
    },
    Field {
        key: "jpeg_quality",
        label: "Quality (1–100)",
        choices: &[],
    },
    Field {
        key: "convert_only",
        label: "Convert Only",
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
        choices: &["bounded", "disabled"],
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
        choices: &["always-use-encoded", "keep-original-if-larger"],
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
        choices: &["skip", "overwrite", "rename"],
    },
    Field {
        key: "threads",
        label: "Threads (0 = automatic)",
        choices: &[],
    },
    Field {
        key: "log_mode",
        label: "Log mode",
        choices: &["cli", "silent", "both", "file"],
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
            let mut row = div()
                .flex()
                .items_center()
                .gap_3()
                .child(div().w(px(220.)).text_sm().child(tr(field.label)));
            if field.choices.is_empty() {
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
                let choices = field.choices;
                let entity = cx.entity().downgrade();
                row = row.child(
                    Button::new(key)
                        .outline()
                        .flex_1()
                        .label(current.clone())
                        .disabled(disabled)
                        .icon(Icon::new(LucideIcon::ChevronDown))
                        .dropdown_menu(move |mut menu, _, _| {
                            for choice in choices {
                                let entity = entity.clone();
                                menu = menu.item(
                                    PopupMenuItem::new(*choice)
                                        .checked(*choice == current)
                                        .on_click(move |_, window, app| {
                                            let _ = entity.update(app, |this, cx| {
                                                if let Some(tab) = this
                                                    .tabs
                                                    .iter_mut()
                                                    .find(|t| t.profile.id == id)
                                                {
                                                    tab.fields[key].update(cx, |state, cx| {
                                                        state.set_value(*choice, window, cx)
                                                    });
                                                }
                                                cx.notify();
                                            });
                                        }),
                                );
                            }
                            menu
                        }),
                );
            }
            fields.push(row.into_any_element());
        }
        if tab.settings_category == SettingsCategory::General {
            fields.push(
                div()
                    .flex()
                    .gap_3()
                    .items_center()
                    .child(tr("Keep job log history (20 jobs)"))
                    .child(
                        Button::new("history-toggle")
                            .label(if tab.draft_log_history { "On" } else { "Off" })
                            .disabled(locked)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(tab) = this.tabs.iter_mut().find(|t| t.profile.id == id)
                                {
                                    tab.draft_log_history = !tab.draft_log_history;
                                }
                                cx.notify();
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
                                    tab.fields = make_fields(&tab.draft, window, cx);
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
