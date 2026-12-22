//! What each command does on the hardware thread.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::time::Duration;

use app_core::AppState;

use crate::messages::Cmd;
use crate::service::board::Board;
use crate::popup::Popup;
use crate::service::worker::publish_bios;

/// How long a power measurement samples.
const POWER_SAMPLE: Duration = Duration::from_secs(2);

/// A panic in one command is reported; the thread carries on.
pub(crate) fn handle(command: Cmd, state: &mut AppState, board: &Board, popup: &mut Popup) -> Result<(), String> {
    catch_unwind(AssertUnwindSafe(|| run(command, state, board, popup))).unwrap_or_else(|_| {
        let text = "That action failed with an internal error; see the log.";
        board.say(text, true);
        Err(text.to_string())
    })
}

fn run(command: Cmd, state: &mut AppState, board: &Board, popup: &mut Popup) -> Result<(), String> {
    match command {
        Cmd::BatteryOptimize(config) => {
            let report = state.optimize_for_battery(&config);
            publish_battery_run(state, board, report, "Battery saver");
        }
        Cmd::BatteryRestore => {
            let report = state.restore_after_battery_saver();
            publish_battery_run(state, board, report, "Restore");
        }
        Cmd::BatteryMeasurePower => measure_power(board),
        Cmd::ReconnectDevices => state.reconnect_devices(),
        Cmd::RefreshBios => publish_bios(board),
        other => return run_lighting(other, state, board, popup),
    }
    Ok(())
}

fn publish_battery_run(state: &AppState, board: &Board, report: battery_hal::Report, what: &str) {
    let needs_root = report.needs_root();
    let summary = report.summary();
    {
        let mut telemetry = board.lock();
        telemetry.battery_report = Some(report);
        telemetry.battery_saver_on = state.battery_saver_is_on();
        telemetry.battery_busy = false;
    }
    if needs_root {
        board.say("Some steps need root; see the results list", true);
    } else {
        board.say(format!("{what}: {summary}"), false);
    }
}

fn measure_power(board: &Board) {
    let package = battery_hal::sample_package_watts(POWER_SAMPLE);
    let system = battery_hal::sample_system_watts();
    let mut telemetry = board.lock();
    telemetry.battery.package_watts = package;
    telemetry.battery.system_watts = system;
    telemetry.battery_busy = false;
}

pub(crate) fn publish_keyboard(state: &AppState, board: &Board) {
    let colors = state.keyboard_colors();
    let brightness = state.keyboard_brightness();
    let (frame, note) = state.keyboard_picture();
    let mut telemetry = board.lock();
    telemetry.keyboard_frame = frame;
    telemetry.keyboard_note = note;
    telemetry.keyboard_colors = colors;
    telemetry.keyboard_brightness = brightness;
}

/// Keyboard, mouse and profile commands.
fn run_lighting(command: Cmd, state: &mut AppState, board: &Board, popup: &mut Popup) -> Result<(), String> {
    let missing = !state.connect_keyboard();
    board.lock().keyboard_missing = missing;
    let mut result = if missing && needs_keyboard(&command) {
        Err("keyboard not reachable (another program may be holding it)".to_string())
    } else {
        Ok(())
    };
    match command {
        // No message: painting sends one of these per key, and the keys show it.
        Cmd::KeyboardZones(zones) => state.set_keyboard_zones(&zones),
        // No message: a dragged slider sends this again and again.
        Cmd::KeyboardFill(red, green, blue) => state.set_all_keys(red, green, blue),
        Cmd::KeyboardBrightness(level) => state.set_keyboard_brightness(level),
        Cmd::KeyboardLightKey(up) => {
            state.step_keyboard_brightness(up);
            let level = state.keyboard_brightness();
            {
                let mut telemetry = board.lock();
                telemetry.keyboard_brightness = level;
                telemetry.light_key_presses += 1;
            }
            let percent = u32::from(level) * 100 / u32::from(app_config::MAX_BRIGHTNESS);
            popup.show("Keyboard light", &format!("{percent}%"));
        }
        Cmd::KeyboardStartup(red, green, blue) => match state.save_startup_colour(red, green, blue) {
            Ok(()) => board.say("Saved one colour for all keys in the keyboard", false),
            Err(error) => board.say(format!("Start-up colour not saved: {error}"), true),
        },
        Cmd::KeyboardStartupEffect(name, speed, on_key_press) => {
            match state.save_startup_effect(&name, speed, on_key_press) {
                Ok(()) => board.say(format!("Saved {name} in the keyboard for start-up"), false),
                Err(error) => board.say(format!("Start-up effect not saved: {error}"), true),
            }
        }
        Cmd::KeyboardEffect(name, speed, on_key_press) => {
            let worked = state.set_keyboard_effect(&name, speed, on_key_press);
            let outcome = if worked { "set" } else { "failed" };
            board.say(format!("Effect {name} {outcome}"), !worked);
            if !worked {
                result = result.and(Err("keyboard write failed".to_string()));
            }
        }
        Cmd::KeyboardAnimation(None) => {
            state.stop_animation_and_repaint();
            board.say("Animation stopped", false);
        }
        Cmd::KeyboardAnimation(Some((name, speed, [red, green, blue]))) => {
            // Silent when it works: a dragged colour sends this again and again.
            if !state.start_animation(&name, (red, green, blue), speed) {
                board.say(format!("Unknown animation {name}"), true);
            }
        }
        other => run_devices_and_profiles(other, state, board),
    }
    publish_keyboard(state, board);
    result
}

fn needs_keyboard(command: &Cmd) -> bool {
    matches!(
        command,
        Cmd::KeyboardZones(_)
            | Cmd::KeyboardFill(..)
            | Cmd::KeyboardBrightness(_)
            | Cmd::KeyboardEffect(..)
    )
}

/// The external devices cannot be read back, so the message says what was sent.
fn run_devices_and_profiles(command: Cmd, state: &mut AppState, board: &Board) {
    match command {
        Cmd::RedragonColor(red, green, blue) => {
            state.set_redragon_color(red, green, blue);
            board.say(format!("Redragon: #{red:02X}{green:02X}{blue:02X}"), false);
        }
        Cmd::RedragonEffect(index, speed) => {
            state.set_redragon_effect(index, speed);
            board.say("Redragon effect set", false);
        }
        Cmd::LogitechColor(red, green, blue) => {
            state.set_logitech_color(red, green, blue);
            board.say(format!("G502: #{red:02X}{green:02X}{blue:02X}"), false);
        }
        Cmd::SaveProfile(name) => {
            let saved = state.save_profile(&name);
            board.lock().profiles = state.list_profiles();
            match saved {
                Some(path) => board.say(format!("Saved \"{name}\" to {}", path.display()), false),
                None => board.say(format!("Could not save \"{name}\"; see the log"), true),
            }
        }
        Cmd::LoadProfile(name) => {
            let loaded = state.load_profile(&name);
            let text = if loaded { "Loaded" } else { "Could not load" };
            board.say(format!("{text} \"{name}\""), !loaded);
        }
        _ => log::error!("a command reached the wrong handler"),
    }
}
