//! Lets the scroll wheel nudge a slider under the pointer. Used only for the
//! keyboard's sliders: a stray scroll there changes nothing that matters.

use eframe::egui;

/// Scroll distance, in points, for one step of the slider.
const POINTS_PER_STEP: f32 = 30.0;

/// Returns true when the value changed. The page does not scroll meanwhile.
pub(crate) fn adjust(ui: &egui::Ui, slider: &egui::Response, value: &mut u8, lowest: u8, highest: u8) -> bool {
    if !slider.hovered() {
        return false;
    }
    let scrolled = ui.input_mut(|input| {
        let scrolled = input.smooth_scroll_delta.y;
        input.smooth_scroll_delta = egui::Vec2::ZERO;
        scrolled
    });
    // Kept between frames, because one notch arrives spread over several.
    let waiting_id = slider.id.with("wheel");
    let waiting = ui.data(|data| data.get_temp::<f32>(waiting_id)).unwrap_or(0.0) + scrolled;
    let steps = (waiting / POINTS_PER_STEP).trunc();
    ui.data_mut(|data| data.insert_temp(waiting_id, waiting - steps * POINTS_PER_STEP));
    let wanted = (i32::from(*value) + steps as i32).clamp(i32::from(lowest), i32::from(highest)) as u8;
    let changed = wanted != *value;
    *value = wanted;
    changed
}
