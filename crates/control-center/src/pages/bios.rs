//! The firmware's hidden settings.

use app_config::bios_map::OC_MENU_HELPER;
use app_core::BiosSettings;
use eframe::egui::{self, RichText};

use crate::app::App;
use crate::widgets::{caption, card, title};

fn on_off(value: bool) -> &'static str {
    if value { "On" } else { "Off" }
}

/// (name, value, what it is) for the settings that are only shown.
fn read_only_rows(settings: &BiosSettings) -> Vec<(&'static str, String, &'static str)> {
    let mut rows = Vec::new();
    let missing = "Not offered by this firmware".to_string();
    rows.push((
        "Memory overclock",
        settings.memory_overclock.map_or(missing.clone(), |on| on_off(on).to_string()),
        "Runs the RAM above its standard speed.",
    ));
    rows.push((
        "CPU voltage offset",
        settings.voltage_offset.map_or(missing.clone(), |(now, most)| format!("{now} mV of {most}")),
        "Undervolting: cooler, but too much makes the computer unstable.",
    ));
    rows.push((
        "Power on when the charger is connected",
        settings.power_on_with_ac.map_or(missing, |on| on_off(on).to_string()),
        "Starts the laptop by itself when mains power arrives.",
    ));
    rows
}

impl App {
    pub(crate) fn bios_page(&mut self, ui: &mut egui::Ui) {
        title(ui, "BIOS settings", "Stored by the firmware. A change shows after a restart.");
        let Some(settings) = self.view.bios else {
            caption(ui, "The firmware settings could not be read; see the log.");
            return;
        };
        self.oc_menu_card(ui, settings.oc_menu_shown);
        ui.add_space(10.0);
        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("Also in this firmware").size(16.0).strong());
            caption(ui, "Shown only: this app has never changed these on this laptop.");
            for (name, value, meaning) in read_only_rows(&settings) {
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(name).size(14.0));
                    ui.label(RichText::new(value).size(14.0).strong());
                });
                caption(ui, meaning);
            }
        });
    }

    fn oc_menu_card(&mut self, ui: &mut egui::Ui, shown: Option<bool>) {
        let busy = self.view.bios_busy;
        let installed = self.view.oc_menu_helper;
        let mut wanted = None;
        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("CPU Advanced Performance Menu").size(16.0).strong());
            caption(ui, "An extra settings menu inside BIOS setup.");
            let Some(shown) = shown else {
                ui.label("Not offered by this firmware.");
                return;
            };
            ui.label(if shown { "Shown in BIOS setup" } else { "Hidden" });
            if !installed {
                caption(ui, "To switch it from here, run this once in a terminal:");
                let project = env!("CARGO_MANIFEST_DIR").trim_end_matches("/crates/control-center");
                let command =
                    format!("sudo install -m 755 \"{project}/tools/oc_menu.py\" {OC_MENU_HELPER}");
                ui.add(egui::Label::new(RichText::new(&command).monospace()).selectable(true));
                if ui.button("Copy command").clicked() {
                    ui.ctx().copy_text(command);
                }
                return;
            }
            let text = if shown { "Hide it" } else { "Show it" };
            ui.horizontal(|ui| {
                if ui.add_enabled(!busy, egui::Button::new(text)).clicked() {
                    wanted = Some(!shown);
                }
                if busy {
                    ui.spinner();
                }
            });
            caption(ui, "Asks for your password. A copy of the old value is kept.");
        });
        if let Some(shown) = wanted {
            self.board.lock().bios_busy = true;
            self.set_oc_menu(shown);
        }
    }
}
