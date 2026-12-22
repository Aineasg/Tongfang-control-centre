//! Power, temperature and fan-response limits on the Custom page.

use app_config::limits::{
    DEFAULT_TEMPERATURE_LIMIT, FAN_SWITCH_RANGE, FAN_SWITCH_STEP_MILLISECONDS, PL1_RANGE,
    PL2_RANGE, PL4_RANGE, TEMPERATURE_LIMIT_RANGE,
};
use eframe::egui;
use ec_hal::CustomSettings;

use crate::curve_rules::{Limit, order_limits};
use crate::widgets::caption;

fn power_sliders(ui: &mut egui::Ui, draft: &mut CustomSettings) {
    let sliders = [
        (Limit::Pl1, "PL1 — sustained", PL1_RANGE),
        (Limit::Pl2, "PL2 — short bursts", PL2_RANGE),
        (Limit::Pl4, "PL4 — peak", PL4_RANGE),
    ];
    for (limit, label, (lowest, highest)) in sliders {
        let mut limits = (draft.pl1_watts, draft.pl2_watts, draft.pl4_watts);
        let watts = match limit {
            Limit::Pl1 => &mut limits.0,
            Limit::Pl2 => &mut limits.1,
            Limit::Pl4 => &mut limits.2,
        };
        if ui.add(egui::Slider::new(watts, lowest..=highest).suffix(" W").text(label)).changed() {
            (draft.pl1_watts, draft.pl2_watts, draft.pl4_watts) = order_limits(limits, limit);
        }
    }
}

fn temperature_limit(ui: &mut egui::Ui, draft: &mut CustomSettings) {
    let mut on = draft.temperature_limit.is_some();
    if ui.checkbox(&mut on, "Hold the CPU under a temperature").changed() {
        draft.temperature_limit = on.then_some(DEFAULT_TEMPERATURE_LIMIT);
    }
    if let Some(celsius) = draft.temperature_limit.as_mut() {
        let (lowest, highest) = TEMPERATURE_LIMIT_RANGE;
        ui.add(egui::Slider::new(celsius, lowest..=highest).suffix(" °C"));
        caption(ui, "The processor slows itself down instead of going past this.");
    }
}

fn fan_switch_speed(ui: &mut egui::Ui, draft: &mut CustomSettings) {
    let (fastest, slowest) = FAN_SWITCH_RANGE;
    let mut on = draft.fan_switch_milliseconds.is_some();
    if ui.checkbox(&mut on, "Set the delay between fan speed steps").changed() {
        draft.fan_switch_milliseconds = on.then_some(fastest);
    }
    if let Some(milliseconds) = draft.fan_switch_milliseconds.as_mut() {
        let slider = egui::Slider::new(milliseconds, fastest..=slowest)
            .step_by(f64::from(FAN_SWITCH_STEP_MILLISECONDS))
            .suffix(" ms per 0.5%");
        ui.add(slider);
        caption(ui, "A longer delay is slower and calmer. The fan speed slider always uses the shortest.");
    }
}

pub(super) fn show(ui: &mut egui::Ui, draft: &mut CustomSettings) {
    ui.set_width(ui.available_width());
    power_sliders(ui, draft);
    ui.separator();
    temperature_limit(ui, draft);
    ui.separator();
    fan_switch_speed(ui, draft);
}
