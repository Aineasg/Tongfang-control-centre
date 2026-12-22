//! One file per page.

use eframe::egui;

use crate::app::App;

mod battery;
mod bios;
pub(crate) mod custom;
mod custom_curves;
mod custom_gpu;
mod custom_limits;
mod custom_profiles;
pub(crate) mod devices;
mod fan_graph;
mod fan_slider;
pub(crate) mod keyboard;
mod keyboard_effects;
mod keyboard_grid;
mod performance;

#[derive(PartialEq, Eq, Clone, Copy)]
pub(crate) enum Page {
    Performance,
    Custom,
    Keyboard,
    Battery,
    Devices,
    Bios,
}

impl Page {
    pub(crate) const ALL: [Page; 6] = [
        Page::Performance,
        Page::Custom,
        Page::Keyboard,
        Page::Battery,
        Page::Devices,
        Page::Bios,
    ];

    pub(crate) fn name(self) -> &'static str {
        match self {
            Page::Performance => "Performance",
            Page::Custom => "Custom",
            Page::Keyboard => "Keyboard",
            Page::Battery => "Battery",
            Page::Devices => "Devices",
            Page::Bios => "BIOS",
        }
    }

    /// Unknown names give the first page.
    pub(crate) fn from_name(name: &str) -> Page {
        Page::ALL.into_iter().find(|page| page.name() == name).unwrap_or(Page::Performance)
    }
}

impl App {
    pub(crate) fn page_contents(&mut self, ui: &mut egui::Ui) {
        // Each page scrolls on its own and keeps its own widget ids.
        egui::ScrollArea::vertical().id_salt(self.page.name()).auto_shrink(false).show(ui, |ui| {
            match self.page {
                Page::Performance => self.performance_page(ui),
                Page::Custom => self.custom_page(ui),
                Page::Keyboard => self.keyboard_page(ui),
                Page::Battery => self.battery_page(ui),
                Page::Devices => self.devices_page(ui),
                Page::Bios => self.bios_page(ui),
            }
        });
    }
}
