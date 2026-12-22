//! The parts around every page: status bar, progress, navigation, messages.

use std::time::Duration;

use eframe::egui::{self, RichText};
use ec_hal::ActiveMode;

use crate::app::App;
use crate::idle_loop::wait_for_next_frame;
use crate::messages::Telemetry;
use crate::pages::Page;
use crate::theme::{HOT, MUTED, OK, VIOLET, WARN};

const TOAST_TIME: Duration = Duration::from_secs(4);

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        wait_for_next_frame(frame);
        self.sync_from_service();
        egui::Panel::top("status").show(ui, |ui| {
            status_bar(ui, &self.view);
        });
        egui::Panel::left("pages").resizable(false).exact_size(150.0).show(ui, |ui| {
            ui.add_space(8.0);
            for page in Page::ALL {
                let button = egui::Button::selectable(self.page == page, RichText::new(page.name()).size(15.0))
                    .min_size(egui::vec2(ui.available_width(), 32.0));
                if ui.add(button).clicked() {
                    self.page = page;
                }
            }
        });
        egui::CentralPanel::default().show(ui, |ui| self.page_contents(ui));
        self.show_toast(ui);
    }
}

/// The mode in force, following the mode button.
pub(crate) fn active_mode(view: &Telemetry) -> Option<ActiveMode> {
    let limits = view.sensors.as_ref().map(|sensors| sensors.limits);
    view.just_written.or_else(|| view.mode_state.and_then(|state| state.active(limits)))
}

pub(crate) fn mode_name(view: &Telemetry) -> &'static str {
    match active_mode(view) {
        Some(ActiveMode::Ready(mode)) => mode.label(),
        Some(ActiveMode::Custom) => "Custom",
        None => "Unknown mode",
    }
}

fn status_bar(ui: &mut egui::Ui, view: &Telemetry) {
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new("Control Center").size(17.0).strong());
        ui.separator();
        let Some(sensors) = &view.sensors else {
            ui.colored_label(WARN, "No EC readings — see system/README.md");
            return;
        };
        ui.label(RichText::new(mode_name(view)).color(VIOLET).strong());
        if view.mode_state.is_some_and(|state| state.boost) {
            ui.colored_label(HOT, "Fan boost");
        } else if let Some(floor) = view.mode_state.map(|state| state.minimum_fan_percent)
            && floor > 0 {
                ui.colored_label(WARN, format!("Fans at least {floor}%"));
            }
        ui.separator();
        let (color, source) = if sensors.on_ac { (OK, "AC power") } else { (WARN, "Battery") };
        ui.colored_label(color, source);
        ui.separator();
        let (pl1, pl2) = sensors.limits;
        ui.label(format!("CPU {}°C", sensors.cpu_temperature));
        ui.label(format!("Fans {} / {} RPM", sensors.cpu_rpm, sensors.gpu_rpm));
        ui.label(RichText::new(format!("Limits {pl1} / {pl2} W")).color(MUTED));
        writing_note(ui, view);
    });
    ui.add_space(4.0);
}

/// Inside the status bar, so nothing on the page moves while writing.
fn writing_note(ui: &mut egui::Ui, view: &Telemetry) {
    let Some(writing) = &view.writing else { return };
    ui.separator();
    ui.spinner();
    let percent = (writing.done * 100).checked_div(writing.total).unwrap_or(0);
    ui.label(RichText::new(format!("{}… {percent}%", writing.title)).color(MUTED));
}

impl App {
    fn show_toast(&mut self, ui: &mut egui::Ui) {
        let Some((message, shown_at)) = &self.toast else { return };
        let left = TOAST_TIME.saturating_sub(shown_at.elapsed());
        if left.is_zero() {
            self.toast = None;
            return;
        }
        // Nothing else may wake the window to take the message away.
        ui.ctx().request_repaint_after(left);
        let color = if message.is_error { HOT } else { OK };
        // Floating, so it does not move the page when it appears.
        egui::Area::new(egui::Id::new("toast"))
            .anchor(egui::Align2::CENTER_BOTTOM, egui::vec2(0.0, -16.0))
            .order(egui::Order::Foreground)
            .interactable(false)
            .show(ui.ctx(), |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| ui.colored_label(color, &message.text));
            });
    }
}
