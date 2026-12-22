//! The row of saved profiles on the Custom page.

use app_config::limits::LONGEST_SLOT_NAME;
use app_core::CustomSlots;
use eframe::egui;

use super::custom::CustomForm;

/// Picks which profile is edited. Returns a new name to save for the one shown.
pub(super) fn row(ui: &mut egui::Ui, form: &mut CustomForm, slots: &CustomSlots) -> Option<String> {
    let mut clicked = None;
    ui.horizontal_wrapped(|ui| {
        for (index, name) in slots.names.iter().enumerate() {
            // The dot marks the profile the laptop was last given.
            let label = if index == slots.selected { format!("• {name}") } else { name.clone() };
            if ui.selectable_label(index == form.shown, label).clicked() {
                clicked = Some(index);
            }
        }
    });
    let mut rename = None;
    ui.horizontal(|ui| {
        ui.label("Name");
        let field = egui::TextEdit::singleline(&mut form.name)
            .char_limit(LONGEST_SLOT_NAME)
            .desired_width(200.0);
        let left = ui.add(field).lost_focus();
        let typed = form.name.trim();
        if left && !typed.is_empty() && slots.names.get(form.shown).is_some_and(|old| old != typed) {
            rename = Some(typed.to_string());
        }
    });
    // Switched after the name field, so a rename goes to the profile it was typed for.
    if let Some(index) = clicked
        && index != form.shown {
            form.show(index, slots);
        }
    rename
}
