//! The fan speed slider: Auto at the left, fan boost at the right.

use eframe::egui::{self, RichText};
use ec_hal::{FAN_SPEED_AUTO, FAN_SPEED_MAX};

use crate::app::App;
use crate::messages::EcRequest;
use crate::theme::{HOT, INK, MUTED, WARN};
use crate::widgets::{caption, card, released};

const STEP_PERCENT: f64 = 10.0;

/// The big word beside the slider.
fn describe(percent: u8) -> (String, egui::Color32) {
    match percent {
        FAN_SPEED_AUTO => ("Auto".to_string(), INK),
        FAN_SPEED_MAX => ("Max".to_string(), HOT),
        percent => (format!("{percent}%"), WARN),
    }
}

impl App {
    pub(crate) fn fan_card(&mut self, ui: &mut egui::Ui) {
        let confirmed = self.view.mode_state.map_or(FAN_SPEED_AUTO, |state| {
            if state.boost { FAN_SPEED_MAX } else { state.minimum_fan_percent }
        });
        let written = self.wanted_fan.unwrap_or(confirmed);
        let mut percent = self.fan_drag.unwrap_or(written);
        let mut send = None;
        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new("Fan speed").size(16.0).strong());
                let (word, color) = describe(percent);
                ui.label(RichText::new(word).size(22.0).color(color));
            });
            ui.scope(|ui| {
                ui.spacing_mut().slider_width = ui.available_width() - 90.0;
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Auto").color(MUTED));
                    let slider = egui::Slider::new(&mut percent, FAN_SPEED_AUTO..=FAN_SPEED_MAX)
                        .step_by(STEP_PERCENT)
                        .show_value(false);
                    let response = ui.add(slider);
                    ui.label(RichText::new("Max").color(MUTED));
                    if response.dragged() {
                        self.fan_drag = Some(percent);
                    }
                    if released(&response) {
                        self.fan_drag = None;
                        send = Some(percent);
                    }
                });
            });
            caption(ui, "Never slower than this; the fans still speed up with heat. Choosing a mode returns to Auto.");
            if written > FAN_SPEED_AUTO && written < FAN_SPEED_MAX {
                caption(ui, "The mode button is paused while a speed is set.");
            }
        });
        if let Some(percent) = send
            && percent != written {
                self.send_ec(EcRequest::FanSpeed(percent));
            }
    }
}
