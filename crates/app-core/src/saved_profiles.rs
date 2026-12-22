//! Saved lighting profiles.

use std::path::PathBuf;

use crate::AppState;

impl AppState {
    pub fn list_profiles(&self) -> Vec<String> {
        profiles::list_profiles()
    }

    /// The file written, or `None` when saving failed.
    pub fn save_profile(&self, name: &str) -> Option<PathBuf> {
        let state = profiles::collect_state(&self.keyboard, Some(&self.redragon), Some(&self.logitech));
        profiles::save_profile(name, &state)
    }

    pub fn load_profile(&mut self, name: &str) -> bool {
        let Some(state) = profiles::load_profile(name) else { return false };
        self.stop_animation();
        profiles::apply_state(&state, &mut self.keyboard, Some(&mut self.redragon), Some(&mut self.logitech));
        true
    }

    pub(crate) fn save_last_state(&self) {
        let state = profiles::collect_state(&self.keyboard, Some(&self.redragon), Some(&self.logitech));
        profiles::save_last_state(&state);
    }
}
