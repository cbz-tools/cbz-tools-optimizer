use super::*;

impl OptimizerApp {
    pub(super) fn any_text_input_focused(&self, window: &Window, cx: &gpui_kit::App) -> bool {
        self.tabs.iter().any(|tab| {
            tab.name.read(cx).focus_handle(cx).is_focused(window)
                || tab
                    .fields
                    .values()
                    .any(|field| field.read(cx).focus_handle(cx).is_focused(window))
        }) || self
            .rename_input
            .read(cx)
            .focus_handle(cx)
            .is_focused(window)
    }

    pub(super) fn handle_shortcut(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = event.keystroke.key.to_ascii_lowercase();
        let settings_tab = self
            .selected_index()
            .filter(|&index| self.tabs[index].settings_expanded)
            .map(|index| self.tabs[index].profile.id);

        if key == "escape" {
            if self.modal_open() {
                self.dismiss_top_dialog(window, cx);
                cx.stop_propagation();
                cx.notify();
            } else if let Some(id) = settings_tab {
                self.cancel_settings(id, window, cx);
                cx.stop_propagation();
            }
            return;
        }

        if self.modal_open() {
            let text_dialog_open = self.show_help || self.log_dialog.is_some();
            if text_dialog_open && event.keystroke.modifiers.control {
                match key.as_str() {
                    "a" => {
                        TextSelection::clear(window, cx);
                        if self.log_dialog.is_some() {
                            self.log_all_selected = true;
                        } else if self.show_help {
                            self.help_all_selected = true;
                        }
                        cx.notify();
                    }
                    "c" => {
                        let text = if self.log_dialog.is_some() && self.log_all_selected {
                            self.log_copy_text.clone()
                        } else if self.show_help && self.help_all_selected {
                            HELP_TEXT.to_owned()
                        } else {
                            TextSelection::selected_text(window, cx)
                        };
                        if !text.is_empty() {
                            cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(text));
                        }
                    }
                    _ => {}
                }
            }
            cx.stop_propagation();
            return;
        }

        if settings_tab.is_some() {
            return;
        }
        if self.any_text_input_focused(window, cx) {
            return;
        }

        if event.keystroke.modifiers.control {
            match key.as_str() {
                "a" if self.active_job.is_none() => {
                    if let Some(index) = self.selected_index() {
                        let tab = &mut self.tabs[index];
                        let visible = tab.visible_indices();
                        tab.selection.select_all(&tab.files, &visible);
                        cx.notify();
                    }
                }
                "c" => self.copy_selected_paths(cx),
                "v" => {
                    if let Some(id) = self.selected_id() {
                        self.add_paths(id, read_clipboard_files());
                        cx.notify();
                    }
                }
                _ => {}
            }
        } else if key == "up" || key == "arrowup" || key == "down" || key == "arrowdown" {
            if !event.keystroke.modifiers.alt
                && self.active_job.is_none()
                && let Some(index) = self.selected_index()
            {
                let tab = &mut self.tabs[index];
                let visible = tab.visible_indices();
                let delta = if key == "up" || key == "arrowup" {
                    -1
                } else {
                    1
                };
                if let Some(id) = tab.selection.move_cursor(
                    &tab.files,
                    &visible,
                    delta,
                    event.keystroke.modifiers.shift,
                ) && let Some(visible_index) = visible.iter().position(|&file_index| {
                    tab.files.get(file_index).is_some_and(|file| file.id == id)
                }) {
                    self.queue_scroll
                        .scroll_to_item(visible_index, gpui_kit::ScrollStrategy::Nearest);
                    cx.notify();
                }
            }
        } else if key == "delete"
            && self.active_job.is_none()
            && let Some(id) = self.selected_id()
        {
            self.remove_selected(id);
            cx.notify();
        }
    }

    fn copy_selected_paths(&mut self, _cx: &mut Context<Self>) {
        let Some(index) = self.selected_index() else {
            return;
        };
        let tab = &self.tabs[index];
        let text = tab
            .visible_indices()
            .into_iter()
            .filter_map(|file_index| {
                let file = &tab.files[file_index];
                tab.selection
                    .selected
                    .contains(&file.id)
                    .then(|| validation::display_path(&file.path))
            })
            .collect::<Vec<_>>()
            .join("\r\n");
        if text.is_empty() {
            return;
        }
        #[cfg(windows)]
        if let Err(error) = clipboard_win::set_clipboard_string(&text) {
            self.banner = Some(format!(
                "Could not copy selected paths to the clipboard: {error:?}"
            ));
        }
        #[cfg(not(windows))]
        _cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(text));
    }
}

#[cfg(windows)]
fn read_clipboard_files() -> Vec<PathBuf> {
    use clipboard_win::{Clipboard, Getter, formats};
    if let Ok(_clipboard) = Clipboard::new_attempts(3) {
        let mut files = Vec::new();
        if formats::FileList.read_clipboard(&mut files).is_ok() && !files.is_empty() {
            return files.into_iter().map(PathBuf::from).collect();
        }
        let mut text = String::new();
        if formats::Unicode.read_clipboard(&mut text).is_ok() {
            return text
                .lines()
                .map(|line| PathBuf::from(line.trim().trim_matches('"')))
                .filter(|path| !path.as_os_str().is_empty())
                .collect();
        }
    }
    Vec::new()
}

#[cfg(not(windows))]
fn read_clipboard_files() -> Vec<PathBuf> {
    Vec::new()
}
