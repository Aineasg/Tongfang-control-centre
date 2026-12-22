//! A custom profile's GPU clock offsets, on the Custom page.

use app_config::gpu::{CORE_OFFSET_RANGE, MEMORY_OFFSET_RANGE};
use app_core::ClockOffsets;
use eframe::egui;

use crate::widgets::caption;

const CORE_STEP: f64 = 5.0;
const MEMORY_STEP: f64 = 20.0;

/// `current` is what LACT has now; `None` when the service does not answer.
pub(super) fn show(ui: &mut egui::Ui, draft: &mut Option<ClockOffsets>, current: Option<ClockOffsets>) {
    ui.set_width(ui.available_width());
    let mut on = draft.is_some();
    let can_change = current.is_some() || on;
    let checkbox = egui::Checkbox::new(&mut on, "Set GPU clock offsets with this profile");
    if ui.add_enabled(can_change, checkbox).changed() {
        // Starts from what the card has now, so ticking the box changes nothing.
        *draft = if on { current } else { None };
    }
    if !can_change {
        caption(ui, "The LACT service is not answering, so the GPU cannot be set.");
    }
    let Some(offsets) = draft else { return };
    let (lowest, highest) = CORE_OFFSET_RANGE;
    let core = egui::Slider::new(&mut offsets.core_mhz, lowest..=highest).step_by(CORE_STEP);
    ui.add(core.suffix(" MHz").text("Core clock offset"));
    let (lowest, highest) = MEMORY_OFFSET_RANGE;
    let memory = egui::Slider::new(&mut offsets.memory_mhz, lowest..=highest).step_by(MEMORY_STEP);
    ui.add(memory.text("Memory offset"));
    caption(
        ui,
        "Numbers as LACT shows them; the memory clock moves by half. Leaving this profile \
         puts your own offsets back. Too high can freeze the screen until a restart.",
    );
}
