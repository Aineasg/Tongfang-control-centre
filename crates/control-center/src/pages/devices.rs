//! The external keyboard and mouse.

use app_config::rgb::scale_to_u8;
use eframe::egui;

use crate::app::App;
use crate::messages::Cmd;
use crate::widgets::{caption, card, released, status_dot, swatches, title};

/// Redragon K552 hardware effects and the index its driver knows them by.
const REDRAGON_EFFECTS: [(&str, usize); 7] = [
    ("Breathing", 1),
    ("Spectrum cycle", 2),
    ("Wave short", 3),
    ("Wave long", 4),
    ("Wheel", 5),
    ("Reactive", 6),
    ("Reactive ripple", 7),
];

pub(crate) struct DevicesForm {
    redragon_effect: Option<usize>,
    redragon_speed: i32,
}

impl Default for DevicesForm {
    fn default() -> Self {
        Self { redragon_effect: None, redragon_speed: 50 }
    }
}

/// Name, connection dot and a palette. Returns the colour clicked, in 0-255.
fn device_card(ui: &mut egui::Ui, name: &str, connected: bool) -> Option<(u8, u8, u8)> {
    let mut chosen = None;
    card().show(ui, |ui| {
        ui.horizontal(|ui| {
            status_dot(ui, connected);
            ui.strong(name);
            caption(ui, if connected { "connected" } else { "not connected" });
        });
        ui.add_enabled_ui(connected, |ui| {
            if let Some([red, green, blue]) = swatches(ui, None) {
                chosen = Some((scale_to_u8(red), scale_to_u8(green), scale_to_u8(blue)));
            }
        });
    });
    ui.add_space(10.0);
    chosen
}

impl App {
    pub(crate) fn devices_page(&mut self, ui: &mut egui::Ui) {
        title(ui, "Devices", "External lighting. Checked again every few seconds.");
        let (redragon, logitech) = self.view.devices;
        if let Some((red, green, blue)) = device_card(ui, "Redragon K552 keyboard", redragon) {
            self.devices.redragon_effect = None;
            self.send(Cmd::RedragonColor(red, green, blue));
        }
        if let Some((red, green, blue)) = device_card(ui, "Logitech G502 mouse", logitech) {
            self.send(Cmd::LogitechColor(red, green, blue));
        }
        card().show(ui, |ui| {
            ui.add_enabled_ui(redragon, |ui| self.redragon_effects(ui));
        });
    }

    fn redragon_effects(&mut self, ui: &mut egui::Ui) {
        ui.strong("Redragon effects");
        let mut start = None;
        ui.horizontal_wrapped(|ui| {
            for (name, index) in REDRAGON_EFFECTS {
                if ui.selectable_label(self.devices.redragon_effect == Some(index), name).clicked() {
                    start = Some(index);
                }
            }
        });
        let response = ui.add(egui::Slider::new(&mut self.devices.redragon_speed, 0..=100).text("Speed"));
        if released(&response) {
            start = start.or(self.devices.redragon_effect);
        }
        if let Some(index) = start {
            self.devices.redragon_effect = Some(index);
            self.send(Cmd::RedragonEffect(index, self.devices.redragon_speed));
        }
    }
}
