//! Draws the window with made-up readings and saves it as an image, without
//! touching any hardware: `preview <page name> <output.ppm>`. With PREVIEW_STAY
//! set it stays open and redraws as the service makes it do, for
//! `tools/pretend_desktop.py`.

use std::io::Write;

use app_config::ec_map::FAN_TABLE_LENGTH;
use eframe::egui;
use ec_hal::{ActiveMode, BatteryMode, CustomSettings, FactoryTables, FanTable, ModeState, ReadyMode, SensorReadings};
use control_center::app::App;
use control_center::messages::{Telemetry, Writing};

/// Frames drawn before the screenshot, so sizes have settled.
const SETTLE_FRAMES: u32 = 20;
const REDRAW_EVERY: std::time::Duration = std::time::Duration::from_millis(100);

struct Preview {
    app: App,
    output: String,
    frames: u32,
    stays: bool,
}

fn made_up_table() -> FanTable {
    let mut bytes = [0u8; FAN_TABLE_LENGTH];
    for side in [0, 0x30] {
        for slot in 0..16 {
            bytes[side + slot] = 48 + 4 * slot as u8;
            bytes[side + 0x20 + slot] = (slot as u8 * 10).min(100) * 2;
        }
    }
    FanTable::from_bytes(bytes)
}

fn made_up_telemetry(writing: bool) -> Telemetry {
    let tables = FactoryTables { turbo: made_up_table(), gaming: made_up_table(), office: made_up_table() };
    let mut telemetry = Telemetry {
        sensors: Some(SensorReadings {
            cpu_rpm: 2900,
            gpu_rpm: 2400,
            cpu_temperature: 68,
            board_temperature: 51,
            limits: (75, 85),
            on_ac: true,
        }),
        mode_state: Some(ModeState {
            mode: Some(ActiveMode::Ready(ReadyMode::Gaming)),
            boost: false,
            minimum_fan_percent: std::env::var("PREVIEW_FAN").ok().and_then(|text| text.parse().ok()).unwrap_or(0),
            battery: Some(BatteryMode::Stationary),
        }),
        custom_slots: app_core::CustomSlots {
            names: ["Profile 1", "Quiet", "Profile 3", "Profile 4", "Profile 5"].map(String::from).to_vec(),
            selected: 0,
            setups: vec![CustomSettings::official_default(&tables); 5],
            gpu: vec![Some(app_core::ClockOffsets { core_mhz: 100, memory_mhz: 520 }); 5],
            saved: vec![true; 5],
        },
        turbo_oc: true,
        gpu_offsets: Some(app_core::ClockOffsets { core_mhz: 130, memory_mhz: 1500 }),
        custom_version: 1,
        factory: Some(tables),
        profiles: vec!["work".to_string(), "night".to_string()],
        devices: (true, false),
        bios: Some(app_core::BiosSettings {
            oc_menu_shown: Some(true),
            memory_overclock: Some(false),
            voltage_offset: Some((0, 100)),
            power_on_with_ac: None,
            color_calibration: true,
        }),
        oc_menu_helper: std::env::var("PREVIEW_HELPER").is_ok(),
        ..Telemetry::default()
    };
    if writing {
        telemetry.queued = 1;
        telemetry.writing = Some(Writing { title: "Turbo mode".to_string(), done: 60, total: 150 });
    }
    telemetry
}

fn save(image: &egui::ColorImage, path: &str) -> std::io::Result<()> {
    let mut file = std::fs::File::create(path)?;
    writeln!(file, "P6\n{} {}\n255", image.width(), image.height())?;
    let mut bytes = Vec::with_capacity(image.pixels.len() * 3);
    for pixel in &image.pixels {
        bytes.extend_from_slice(&[pixel.r(), pixel.g(), pixel.b()]);
    }
    file.write_all(&bytes)
}

impl eframe::App for Preview {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        eframe::App::ui(&mut self.app, ui, frame);
        if self.stays {
            return;
        }
        self.frames += 1;
        if self.frames == SETTLE_FRAMES {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
        }
        let image = ui.input(|input| {
            input.raw.events.iter().find_map(|event| match event {
                egui::Event::Screenshot { image, .. } => Some(image.clone()),
                _ => None,
            })
        });
        if let Some(image) = image {
            if let Err(error) = save(&image, &self.output) {
                eprintln!("cannot save {}: {error}", self.output);
            }
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
        }
        ui.ctx().request_repaint();
    }
}

/// From another thread, like the service's updates.
fn redraw_forever(window: egui::Context) {
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(REDRAW_EVERY);
            window.request_repaint();
        }
    });
}

/// Taller than a real window, to see a whole page at once.
fn window_height() -> f32 {
    std::env::var("PREVIEW_HEIGHT").ok().and_then(|text| text.parse().ok()).unwrap_or(740.0)
}

fn main() -> eframe::Result<()> {
    let arguments: Vec<String> = std::env::args().collect();
    let [_, page, output] = arguments.as_slice() else {
        eprintln!("usage: preview <page name> <output.ppm>");
        std::process::exit(2);
    };
    let (page, output) = (page.clone(), output.clone());
    let writing = std::env::var_os("PREVIEW_WRITING").is_some();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([1060.0, window_height()]),
        ..Default::default()
    };
    control_center::idle_loop::run(
        "Control Center preview",
        options,
        Box::new(move |creation| {
            let stays = std::env::var_os("PREVIEW_STAY").is_some();
            if stays {
                redraw_forever(creation.egui_ctx.clone());
            }
            let app = App::preview(&creation.egui_ctx, made_up_telemetry(writing), &page);
            Ok(Box::new(Preview { app, output, frames: 0, stays }))
        }),
    )
}
