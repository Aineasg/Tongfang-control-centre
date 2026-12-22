//! One program: without words it opens the window, `daemon` is the background
//! service, and any other word is a command (see `commands`).

mod logging;

use eframe::egui;
use control_center::app::App;

/// Commands log nothing, so nothing mixes into their one JSON line.
struct NoLog;

impl log::Log for NoLog {
    fn enabled(&self, _: &log::Metadata) -> bool {
        false
    }
    fn log(&self, _: &log::Record) {}
    fn flush(&self) {}
}

fn window() -> eframe::Result<()> {
    logging::start();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1060.0, 740.0])
            .with_min_inner_size([820.0, 560.0])
            .with_title("Control Center"),
        ..Default::default()
    };
    control_center::idle_loop::run(
        "Control Center",
        options,
        Box::new(|creation| Ok(Box::new(App::start(&creation.egui_ctx)?))),
    )
}

fn main() -> eframe::Result<()> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match arguments.first().map(String::as_str) {
        None => return window(),
        Some("daemon") => {
            // To the journal, which keeps it.
            env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
            if let Err(error) = control_center::service::run() {
                log::error!("{error}");
                std::process::exit(1);
            }
        }
        Some(_) => {
            // Failing means a logger is already set, which cannot happen here.
            let _ = log::set_logger(&NoLog);
            control_center::commands::run(&arguments);
        }
    }
    Ok(())
}
