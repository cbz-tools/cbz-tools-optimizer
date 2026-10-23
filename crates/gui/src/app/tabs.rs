use super::*;

impl OptimizerApp {
    pub(super) fn select_tab(&mut self, id: Uuid) {
        if self.active_job.is_some() {
            return;
        }
        if self.tabs.iter().any(|tab| tab.profile.id == id) {
            if self.selected_tab_id != Some(id) {
                self.queue_scroll
                    .scroll_to_item(0, gpui_kit::ScrollStrategy::Top);
            }
            self.selected_tab_id = Some(id);
            self.save_config();
        }
    }

    pub(super) fn create_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.active_job.is_some() {
            return;
        }
        let profile = OptProfile::new(self.tabs.len() + 1);
        let id = profile.id;
        self.tabs.push(TabState::new(profile, window, cx));
        self.selected_tab_id = Some(id);
        self.queue_scroll
            .scroll_to_item(0, gpui_kit::ScrollStrategy::Top);
        self.tab_scroll.scroll_to_item(self.tabs.len() - 1);
        self.save_config();
        cx.notify();
    }

    pub(super) fn duplicate_tab(&mut self, id: Uuid, window: &mut Window, cx: &mut Context<Self>) {
        if self.active_job.is_some() {
            return;
        }
        let Some(index) = self.tabs.iter().position(|tab| tab.profile.id == id) else {
            return;
        };
        let mut profile = self.tabs[index].profile.clone();
        let base = if profile.display_name.trim().is_empty() {
            "Optimize"
        } else {
            profile.display_name.trim()
        };
        profile.id = Uuid::new_v4();
        profile.display_name = format!("{base} (Copy)");
        let duplicate_id = profile.id;
        self.tabs
            .insert(index + 1, TabState::new(profile, window, cx));
        self.selected_tab_id = Some(duplicate_id);
        self.queue_scroll
            .scroll_to_item(0, gpui_kit::ScrollStrategy::Top);
        self.tab_scroll.scroll_to_item(index + 1);
        self.save_config();
        cx.notify();
    }

    pub(super) fn move_tab(&mut self, id: Uuid, delta: isize) {
        if self.active_job.is_some() {
            return;
        }
        let Some(index) = self.tabs.iter().position(|tab| tab.profile.id == id) else {
            return;
        };
        let next = index as isize + delta;
        if next < 0 || next >= self.tabs.len() as isize {
            return;
        }
        self.tabs.swap(index, next as usize);
        self.tab_scroll.scroll_to_item(next as usize);
        self.save_config();
    }

    pub(super) fn begin_rename(&mut self, id: Uuid, window: &mut Window, cx: &mut Context<Self>) {
        if self.active_job.is_some() {
            return;
        }
        let Some(tab) = self.tabs.iter().find(|tab| tab.profile.id == id) else {
            return;
        };
        let name = tab.profile.display_name.clone();
        self.rename_input
            .update(cx, |input, cx| input.set_value(name, window, cx));
        self.rename_tab_id = Some(id);
        self.rename_error = None;
        cx.notify();
    }

    pub(super) fn commit_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.rename_tab_id else { return };
        let name = self
            .rename_input
            .read(cx)
            .value()
            .to_string()
            .trim()
            .to_owned();
        if name.is_empty() {
            self.rename_error = Some("Tab name cannot be empty.".to_owned());
            cx.notify();
            return;
        }
        if !self.config_save_allowed {
            self.rename_error = Some(SAVE_DISABLED.to_owned());
            cx.notify();
            return;
        }
        let Some(index) = self.tabs.iter().position(|tab| tab.profile.id == id) else {
            self.rename_tab_id = None;
            return;
        };
        let mut next = self.config_snapshot();
        if let Some(profile) = next.tabs.iter_mut().find(|profile| profile.id == id) {
            profile.display_name.clone_from(&name);
        }
        if let Err(error) = config::save(&next) {
            self.banner = Some(error.clone());
            self.rename_error = Some(error);
            cx.notify();
            return;
        }
        self.tabs[index].profile.display_name.clone_from(&name);
        self.tabs[index]
            .name
            .update(cx, |input, cx| input.set_value(name, window, cx));
        self.config = next;
        self.rename_tab_id = None;
        self.rename_error = None;
        cx.notify();
    }

    pub(super) fn confirm_delete(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.delete_tab_id else { return };
        if self.tabs.len() <= 1 || self.locked(id) {
            return;
        }
        let Some(index) = self.tabs.iter().position(|tab| tab.profile.id == id) else {
            return;
        };
        if self.log_writer.finalizing() {
            return;
        }
        if !self.log_writer.remove(id) {
            self.banner = Some("Please wait for the previous tab log removal to finish.".into());
            return;
        }
        self.tabs.remove(index);
        self.log_indices.remove(&id);
        self.completion_summaries.remove(&id);
        self.row_height_caches.clear();
        self.last_row_layout = None;
        self.cached_rows = None;
        self.histories.remove(&id);
        self.file_logs.retain(|(tab, _), _| *tab != id);
        if self.selected_tab_id == Some(id) {
            self.selected_tab_id = self
                .tabs
                .get(index.min(self.tabs.len().saturating_sub(1)))
                .map(|tab| tab.profile.id);
            self.queue_scroll
                .scroll_to_item(0, gpui_kit::ScrollStrategy::Top);
            if let Some(selected_index) = self.selected_index() {
                self.tab_scroll.scroll_to_item(selected_index);
            }
        }
        self.delete_tab_id = None;
        self.save_config();
        cx.notify();
    }
}
