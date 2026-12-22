//! Battery: the EC's charging protection, and Linux power settings that can be undone.

use app_config::battery::{AUTO_MAX_FREQ_KHZ, AUTO_OFFLINE_E_CORES, AUTO_OFFLINE_P_CORES};
use battery_hal::{Allowed, BatteryStatus, Config, NvidiaState, Report, StepStatus};
use eframe::egui::{self, RichText};
use ec_hal::{BatteryMode, Command};

use crate::app::App;
use crate::messages::{Cmd, EcRequest};
use crate::theme::{HOT, MUTED, OK};
use crate::widgets::{caption, card, choice, title};

fn or_dash(value: Option<String>) -> String {
    value.unwrap_or_else(|| "—".to_string())
}

fn status_rows(status: &BatteryStatus) -> Vec<(&'static str, String)> {
    let source = status.on_ac.map(|on| if on { "AC" } else { "Battery" }.to_string());
    let turbo = status.turbo_disabled.map(|off| if off { "off" } else { "on" }.to_string());
    let frequency = status.max_freq_khz.map(|khz| format!("{:.2} GHz", khz as f64 / 1_000_000.0));
    let watts = |value: Option<f64>| or_dash(value.map(|watts| format!("{watts:.1} W")));
    vec![
        ("Power source", or_dash(source)),
        ("Charge", or_dash(status.charge_percent.map(|percent| format!("{percent}%")))),
        ("CPUs online", format!("{} of {}", status.online_cpus, status.total_cpus)),
        ("Energy preference", or_dash(status.epp.clone())),
        ("Turbo boost", or_dash(turbo)),
        ("Max frequency", or_dash(frequency)),
        ("PL1", watts(status.pl1_watts)),
        ("CPU package power", watts(status.package_watts)),
        ("Whole system power", watts(status.system_watts)),
    ]
}

/// The vendor app's descriptions, shortened.
fn protection_detail(mode: BatteryMode) -> &'static str {
    match mode {
        BatteryMode::HighCapacity => "Longest time away from the charger",
        BatteryMode::Balanced => "A little less runtime, a longer-lived battery",
        BatteryMode::Stationary => "Longest lifespan, if mostly plugged in",
    }
}

/// The two ready-made sets of choices, with the one in use highlighted.
fn presets(ui: &mut egui::Ui, config: &mut Config) {
    ui.horizontal(|ui| {
        ui.label("Preset");
        for (name, preset) in [("Aggressive", Config::default()), ("Conservative", Config::conservative())] {
            if ui.selectable_label(*config == preset, name).clicked() {
                *config = preset;
            }
        }
    });
}

/// One tick box, greyed out when this user may not write the setting.
fn setting(ui: &mut egui::Ui, allowed: bool, value: &mut bool, label: &str) {
    let answer = ui.add_enabled(allowed, egui::Checkbox::new(value, label));
    answer.on_disabled_hover_text("Needs the newer permissions service (see the note below).");
}

fn choices(ui: &mut egui::Ui, config: &mut Config, allowed: &Allowed) {
    ui.set_width(ui.available_width());
    setting(ui, allowed.epp, &mut config.epp, "Energy preference: power");
    setting(ui, allowed.turbo, &mut config.disable_turbo, "Disable turbo boost");
    setting(ui, allowed.frequency, &mut config.cap_freq, "Cap CPU frequency");
    ui.add_enabled_ui(config.cap_freq && allowed.frequency, |ui| {
        let mut gigahertz = config.max_freq_khz as f64 / 1_000_000.0;
        if ui.add(egui::Slider::new(&mut gigahertz, 0.8..=5.0).suffix(" GHz")).changed() {
            config.max_freq_khz = (gigahertz * 1_000_000.0) as u64;
        }
    });
    setting(ui, allowed.cores, &mut config.offline_p_cores, "Turn off P-cores (keeps CPU 0)");
    setting(ui, allowed.cores, &mut config.limit_e_cores, "Limit E-cores");
    ui.add_enabled_ui(config.limit_e_cores && allowed.cores, |ui| {
        ui.add(egui::Slider::new(&mut config.e_cores_kept, 1..=16).text("kept"));
    });
    setting(ui, allowed.interrupts, &mut config.migrate_irqs, "Move device interrupts to E-cores");
    setting(ui, allowed.power_limit, &mut config.cap_pl1, "Cap CPU power (PL1)");
    ui.add_enabled_ui(config.cap_pl1 && allowed.power_limit, |ui| {
        ui.add(egui::Slider::new(&mut config.pl1_watts, 10..=90).suffix(" W"));
    });
    setting(ui, allowed.aspm, &mut config.pcie_aspm, "PCIe power saving (ASPM)");
    setting(ui, allowed.pcie_sleep, &mut config.pcie_runtime_pm, "PCIe runtime power saving");
    setting(ui, allowed.nvme_sleep, &mut config.nvme_runtime_pm, "NVMe runtime power saving");
    if !allowed.all() {
        caption(ui, "Greyed-out settings need the newer permissions service: docs/BATTERY_OPTIMIZER.md.");
    }
}

/// What happens without pressing anything, and whether the NVIDIA card sleeps.
fn already_handled(ui: &mut egui::Ui, nvidia: Option<&NvidiaState>) {
    let threads = AUTO_OFFLINE_P_CORES.len() + AUTO_OFFLINE_E_CORES.len();
    let gigahertz = AUTO_MAX_FREQ_KHZ as f64 / 1_000_000.0;
    caption(
        ui,
        &format!(
            "Unplugging already switches {threads} threads off, caps the CPU at {gigahertz:.1} GHz \
             and saves PCIe power. The settings here go further."
        ),
    );
    match nvidia {
        None => caption(ui, "NVIDIA card: off."),
        Some(card) if card.asleep => caption(ui, "NVIDIA card: asleep."),
        Some(card) => {
            let holders = card.held_by.join(", ");
            caption(ui, &format!("NVIDIA card: awake. Open in: {holders}"));
        }
    }
}

fn results(ui: &mut egui::Ui, report: &Report) {
    ui.strong("Last run");
    ui.label(report.summary());
    egui::Grid::new("battery_results").num_columns(3).spacing([12.0, 3.0]).show(ui, |ui| {
        for step in &report.steps {
            let (mark, color) = match step.status {
                StepStatus::Ok => ("✔", OK),
                StepStatus::Skipped => ("–", MUTED),
                StepStatus::Denied => ("🔒", HOT),
                StepStatus::Failed => ("✖", HOT),
            };
            ui.colored_label(color, mark);
            ui.label(&step.name);
            ui.label(RichText::new(&step.detail).color(MUTED));
            ui.end_row();
        }
    });
    if report.needs_root() {
        ui.colored_label(HOT, "Locked steps need the newer permissions service; see docs/BATTERY_OPTIMIZER.md.");
    }
}

impl App {
    pub(crate) fn battery_page(&mut self, ui: &mut egui::Ui) {
        title(ui, "Battery protection", "How the laptop charges while plugged in.");
        self.battery_protection(ui);
        ui.add_space(14.0);
        title(ui, "Battery saver", "Every change can be undone here, and a reboot clears them all.");
        self.battery_buttons(ui);
        ui.add_space(6.0);
        ui.columns(2, |columns| {
            card().show(&mut columns[0], |ui| self.battery_state(ui));
            card().show(&mut columns[1], |ui| {
                presets(ui, &mut self.battery_config);
                ui.separator();
                choices(ui, &mut self.battery_config, &self.battery_allowed);
            });
        });
        if let Some(report) = &self.view.battery_report {
            ui.add_space(10.0);
            card().show(ui, |ui| results(ui, report));
        }
    }

    fn battery_protection(&mut self, ui: &mut egui::Ui) {
        let active = self.view.mode_state.and_then(|state| state.battery);
        let mut chosen = None;
        ui.columns(BatteryMode::ALL.len(), |columns| {
            for (column, mode) in columns.iter_mut().zip(BatteryMode::ALL) {
                if choice(column, mode.name(), protection_detail(mode), active == Some(mode)) {
                    chosen = Some(mode);
                }
            }
        });
        if let Some(mode) = chosen {
            self.send_ec(EcRequest::Write(Command::Battery(mode)));
        }
    }

    fn battery_state(&self, ui: &mut egui::Ui) {
        ui.strong("Now");
        egui::Grid::new("battery_now").num_columns(2).spacing([24.0, 4.0]).show(ui, |ui| {
            for (name, value) in status_rows(&self.view.battery) {
                ui.label(RichText::new(name).color(MUTED));
                ui.label(value);
                ui.end_row();
            }
        });
        already_handled(ui, self.view.battery.nvidia.as_ref());
        let idle = !self.view.battery_busy;
        if ui.add_enabled(idle, egui::Button::new("Measure power (2 s)")).clicked() {
            self.send_battery(Cmd::BatteryMeasurePower);
        }
    }

    fn battery_buttons(&self, ui: &mut egui::Ui) {
        let idle = !self.view.battery_busy;
        ui.horizontal(|ui| {
            if ui.add_enabled(idle, egui::Button::new("Optimize for battery")).clicked() {
                self.send_battery(Cmd::BatteryOptimize(Box::new(self.battery_config.without_locked(&self.battery_allowed))));
            }
            let can_restore = idle && self.view.battery_saver_on;
            if ui.add_enabled(can_restore, egui::Button::new("Restore previous settings")).clicked() {
                self.send_battery(Cmd::BatteryRestore);
            }
            if self.view.battery_busy {
                ui.spinner();
            }
        });
        if self.view.battery_saver_on {
            caption(ui, "Battery saver is on. Restore puts everything back.");
        }
    }

    fn send_battery(&self, command: Cmd) {
        self.board.lock().battery_busy = true;
        self.send(command);
    }
}
