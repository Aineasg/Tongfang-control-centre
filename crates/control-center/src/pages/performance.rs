//! Modes, fan speed and live readings.

use app_config::gpu::TURBO_CORE_OFFSET;
use eframe::egui;
use ec_hal::{ActiveMode, Command, ReadyMode};

use crate::app::App;
use crate::app_frame::active_mode;
use crate::messages::EcRequest;
use crate::pages::Page;
use crate::widgets::{card, choice, gauge, title};

fn mode_detail(mode: ReadyMode) -> &'static str {
    match mode {
        ReadyMode::Office => "Quiet and cool · 45 W",
        ReadyMode::Gaming => "Everyday balance · 75 W",
        ReadyMode::Turbo => "Full power, louder · 145 W",
    }
}

impl App {
    pub(crate) fn performance_page(&mut self, ui: &mut egui::Ui) {
        title(ui, "Performance", "Also switched by the laptop's mode button.");
        let chosen = self.mode_cards(ui);
        self.turbo_overclock(ui);
        ui.add_space(10.0);
        card().show(ui, |ui| self.readings(ui));
        ui.add_space(10.0);
        self.fan_card(ui);
        if let Some(request) = chosen {
            self.send_ec(request);
        }
    }

    fn mode_cards(&mut self, ui: &mut egui::Ui) -> Option<EcRequest> {
        let active = self.wanted_mode.or(active_mode(&self.view));
        let mut chosen = None;
        let mut open_custom_page = false;
        ui.columns(ReadyMode::ALL.len() + 1, |columns| {
            for (column, mode) in columns.iter_mut().zip(ReadyMode::ALL) {
                let selected = active == Some(ActiveMode::Ready(mode));
                if choice(column, mode.label(), mode_detail(mode), selected) {
                    chosen = Some(EcRequest::Write(Command::Mode(mode)));
                }
            }
            let column = &mut columns[ReadyMode::ALL.len()];
            let selected = active == Some(ActiveMode::Custom);
            if choice(column, "Custom", "Your limits and curve", selected) {
                // Without the factory curves there is nothing to apply yet:
                // the Custom page reads them.
                if self.view.custom_slots.setups.is_empty() {
                    open_custom_page = true;
                } else {
                    chosen = Some(EcRequest::ApplySelected);
                }
            }
        });
        if open_custom_page {
            self.page = Page::Custom;
        }
        chosen
    }

    /// The vendor app's "OC ON" button on Turbo.
    fn turbo_overclock(&mut self, ui: &mut egui::Ui) {
        let mut on = self.view.turbo_oc;
        let label = format!("Turbo also overclocks the GPU (core +{TURBO_CORE_OFFSET} MHz)");
        let can_change = self.view.gpu_offsets.is_some();
        let answer = ui.add_enabled(can_change, egui::Checkbox::new(&mut on, label));
        let answer = answer.on_hover_text(
            "Set through LACT. Choosing another mode here puts your own offsets back; \
             the laptop's mode button does not.",
        );
        answer.on_disabled_hover_text("The LACT service is not answering.");
        if on != self.view.turbo_oc {
            // Shown at once; the EC thread confirms it.
            self.view.turbo_oc = on;
            self.board.lock().turbo_oc = on;
            self.send_ec(EcRequest::TurboOverclock(on));
        }
    }

    fn readings(&self, ui: &mut egui::Ui) {
        let sensors = self.view.sensors.as_ref();
        // Zero means the sensor could not be read.
        let degrees = |value: i32| if value > 0 { Some(value as f32) } else { None };
        let cpu = sensors.and_then(|sensors| degrees(sensors.cpu_temperature));
        let board = sensors.and_then(|sensors| degrees(sensors.board_temperature));
        let mut dials = vec![(cpu, 100.0, "°", "CPU"), (board, 100.0, "°", "Board")];
        if self.view.gpu.temp > 0 {
            dials.push((Some(self.view.gpu.temp as f32), 100.0, "°", "GPU"));
        }
        let rpm = sensors.map(|sensors| f32::from(sensors.cpu_rpm));
        dials.push((rpm, 6000.0, "", "CPU fan, RPM"));
        let rpm = sensors.map(|sensors| f32::from(sensors.gpu_rpm));
        dials.push((rpm, 6000.0, "", "GPU fan, RPM"));
        // Spread evenly across the card, however many there are.
        ui.columns(dials.len(), |columns| {
            for (column, (value, maximum, unit, label)) in columns.iter_mut().zip(dials) {
                column.vertical_centered(|ui| gauge(ui, value, maximum, unit, label));
            }
        });
    }
}
