//! Custom mode: your own power limits and fan curve, in named profiles.

use app_core::{ClockOffsets, CustomSlots};
use eframe::egui;
use ec_hal::CustomSettings;

use super::{custom_curves, custom_gpu, custom_limits, custom_profiles};
use crate::app::App;
use crate::messages::{EcRequest, Telemetry};
use crate::widgets::{caption, card, title};

#[derive(Default)]
pub(crate) struct CustomForm {
    /// The profile on screen; not necessarily the one the laptop has.
    pub(super) shown: usize,
    /// What is in that profile's name field.
    pub(super) name: String,
    /// What is on screen, not yet written.
    draft: Option<CustomSettings>,
    draft_gpu: Option<ClockOffsets>,
    /// What the draft started as; a difference is an unapplied edit.
    loaded: Option<CustomSettings>,
    loaded_gpu: Option<ClockOffsets>,
    seen_version: u64,
}

impl CustomForm {
    /// Takes new saved settings, without overwriting edits on every frame.
    pub(crate) fn follow(&mut self, view: &Telemetry) {
        if view.custom_version == self.seen_version {
            return;
        }
        self.seen_version = view.custom_version;
        let slots = &view.custom_slots;
        let edited = self.draft != self.loaded || self.draft_gpu != self.loaded_gpu;
        // Edits that are now saved came from this page's own Apply.
        let applied = self.draft.as_ref() == slots.setups.get(self.shown)
            && self.draft_gpu == slots.gpu.get(self.shown).copied().flatten();
        if !edited || applied {
            self.show(slots.selected, slots);
        }
    }

    pub(super) fn show(&mut self, index: usize, slots: &CustomSlots) {
        self.shown = index;
        self.name = slots.names.get(index).cloned().unwrap_or_default();
        self.draft = slots.setups.get(index).cloned();
        self.draft_gpu = slots.gpu.get(index).copied().flatten();
        self.loaded = self.draft.clone();
        self.loaded_gpu = self.draft_gpu;
    }
}

/// Apply, undo and reset. Returns true when Apply was clicked.
fn buttons(ui: &mut egui::Ui, form: &mut CustomForm, view: &Telemetry) -> bool {
    let saved = view.custom_slots.setups.get(form.shown);
    let saved_gpu = view.custom_slots.gpu.get(form.shown).copied().flatten();
    let edited = form.draft.as_ref() != saved || form.draft_gpu != saved_gpu;
    let mut apply = false;
    ui.horizontal(|ui| {
        let idle = view.writing.is_none();
        apply = ui.add_enabled(idle, egui::Button::new("Apply custom mode")).clicked();
        if ui.add_enabled(edited, egui::Button::new("Undo changes")).clicked() {
            form.show(form.shown, &view.custom_slots);
        }
        if let Some(tables) = &view.factory
            && ui.button("Reset to factory").clicked() {
                form.draft = Some(CustomSettings::official_default(tables));
                form.draft_gpu = None;
            }
    });
    if edited {
        caption(ui, "Changes are not applied yet.");
    } else if form.shown != view.custom_slots.selected {
        caption(ui, "Apply to switch the laptop to this profile.");
    }
    apply
}

impl App {
    pub(crate) fn custom_page(&mut self, ui: &mut egui::Ui) {
        title(ui, "Custom mode", "Your own power limits and fan speeds. Nothing changes until Apply.");
        if self.custom.draft.is_none() {
            caption(ui, "The factory fan curves have not been read from the EC yet.");
            let idle = self.view.writing.is_none();
            if ui.add_enabled(idle, egui::Button::new("Read factory curves")).clicked() {
                self.send_ec(EcRequest::ReadFactoryTables);
            }
            return;
        }
        if let Some(name) = custom_profiles::row(ui, &mut self.custom, &self.view.custom_slots) {
            let slot = self.custom.shown;
            self.send_ec(EcRequest::RenameCustomSlot { slot, name });
        }
        // Above the settings, so applying never needs scrolling.
        ui.add_space(6.0);
        if buttons(ui, &mut self.custom, &self.view)
            && let Some(draft) = &self.custom.draft {
                let settings = Box::new(draft.clone());
                let (slot, gpu) = (self.custom.shown, self.custom.draft_gpu);
                self.send_ec(EcRequest::ApplyCustom { slot, settings, gpu });
            }
        ui.add_space(6.0);
        if let Some(draft) = self.custom.draft.as_mut() {
            card().show(ui, |ui| custom_limits::show(ui, draft));
            ui.add_space(10.0);
            card().show(ui, |ui| custom_curves::show(ui, draft));
            ui.add_space(10.0);
        }
        let current = self.view.gpu_offsets;
        card().show(ui, |ui| custom_gpu::show(ui, &mut self.custom.draft_gpu, current));
        ui.add_space(10.0);
    }
}
