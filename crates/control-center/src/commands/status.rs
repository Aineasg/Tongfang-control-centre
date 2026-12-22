//! `status`: reads only the EC window, `sensors` and USB ids. It sends no EC
//! command, wakes no GPU and claims no keyboard.

use std::fs;
use std::os::unix::net::UnixStream;

use app_core::{CustomSlots, EcDesk};
use ec_hal::{
    FAN_SPEED_MAX, Paths, SensorReadings, boost_was_set, custom_was_set,
    fan_floor_was_set, mode_from_limits, read_sensors,
};
use serde_json::{Value, json};

use super::words::EFFECTS;
use crate::protocol::socket_path;

const LOCKDOWN_PATH: &str = "/sys/kernel/security/lockdown";
const LOCKED_DOWN: &str = "this kernel is locked down (cachyos-eac), so it refuses the EC modules; \
     restart and choose the normal cachyos kernel";

/// (name shown, the byte older shells compare with) for the limits in force.
fn mode_of(limits: (u8, u8)) -> (&'static str, i32) {
    match mode_from_limits(limits) {
        Some("Office") => ("office", 0xA0),
        Some("Gaming") => ("balanced", 0x00),
        Some("Turbo") => ("turbo", 0x10),
        Some("Battery") => ("battery", -1),
        _ => ("other", -1),
    }
}

/// What this computer last asked for, read from the runtime files.
struct Asked {
    boost: bool,
    custom: bool,
    floor: u8,
}

/// `speed` is where the fan slider stands.
fn fan_json(readings: &SensorReadings, asked: &Asked) -> Value {
    let Asked { boost, custom, floor } = *asked;
    let (mut mode, byte) = mode_of(readings.limits);
    // Only the shown name changes; "Gaming" stays the id the EC code matches on.
    let mut name = match mode_from_limits(readings.limits) {
        Some("Gaming") => ec_hal::ReadyMode::Gaming.label(),
        Some(other) => other,
        None => "Custom",
    };
    // Custom limits can equal a ready mode's, so the note wins over them.
    if custom {
        (mode, name) = ("custom", "Custom");
    }
    json!({
        "mode": mode,
        "mode_name": name,
        "mode_id": if boost { 0x40 } else { byte },
        "boost": boost,
        "speed": if boost { FAN_SPEED_MAX } else { floor },
        "cpu_rpm": readings.cpu_rpm,
        "gpu_rpm": readings.gpu_rpm,
        "cpu_temp": readings.cpu_temperature,
        "board_temp": readings.board_temperature,
        "on_ac": readings.on_ac,
    })
}

const UNTESTED_MODEL: &str = "this laptop model is not tested: nothing is written to its controller";

/// `lockdown` is the kernel's list with the mode in force in brackets.
fn missing_requirements(acpi: bool, window_readable: bool, lockdown: &str) -> Vec<&'static str> {
    let mut missing = Vec::new();
    let locked_down = lockdown.contains('[') && !lockdown.contains("[none]");
    if locked_down && !(acpi && window_readable) {
        return vec![LOCKED_DOWN];
    }
    if !acpi {
        missing.push("acpi_call module not loaded (sudo modprobe acpi_call)");
    }
    if !window_readable {
        missing.push("EC window unreadable (ec_sys module and permissions, see system/README.md)");
    }
    missing
}

/// The brightness is kept with the lighting; the keyboard cannot be asked.
fn saved_keyboard_brightness() -> Option<u8> {
    let text = store::Db::standard().read("lighting").ok()??;
    let value = text.lines().find_map(|line| line.trim().strip_prefix("brightness:"))?;
    value.trim().parse().ok()
}

fn keyboard_present() -> bool {
    let Ok(devices) = fs::read_dir("/sys/bus/usb/devices") else {
        return false;
    };
    devices.flatten().any(|device| {
        let id = |file: &str| {
            let text = fs::read_to_string(device.path().join(file)).unwrap_or_default();
            u16::from_str_radix(text.trim(), 16).ok()
        };
        id("idVendor") == Some(kbd_hal::VENDOR_ID)
            && id("idProduct").is_some_and(|product| kbd_hal::PRODUCT_IDS.contains(&product))
    })
}

/// Changes need it; without it only reading works.
fn service_is_running() -> bool {
    socket_path().is_some_and(|path| UnixStream::connect(path).is_ok())
}

/// The profiles a shell can offer: only those with something saved.
fn saved_profiles(slots: &CustomSlots) -> Vec<Value> {
    let named = slots.names.iter().zip(&slots.saved).enumerate();
    named.filter(|(_, (_, saved))| **saved).map(|(slot, (name, _))| json!({ "slot": slot, "name": name })).collect()
}

pub(crate) fn status() -> Value {
    let readings = read_sensors();
    let lockdown = fs::read_to_string(LOCKDOWN_PATH).unwrap_or_default();
    let mut missing = missing_requirements(ec_hal::acpi::acpi_available(), readings.is_some(), &lockdown);
    if ec_hal::model::check_this_machine().is_err() {
        missing.insert(0, UNTESTED_MODEL);
    }
    let mut answer = json!({
        "ok": readings.is_some(),
        "ec_ready": missing.is_empty(),
        "missing": missing,
        "kbd": { "present": keyboard_present(), "brightness": saved_keyboard_brightness() },
        "effects": EFFECTS,
        "gui": true,
        "service": service_is_running(),
    });
    let slots = EcDesk::new().custom_slots();
    answer["custom_selected"] = json!(slots.selected);
    answer["custom_profiles"] = json!(saved_profiles(&slots));
    match readings {
        Some(readings) => {
            let paths = Paths::standard().ok();
            let asked = Asked {
                boost: paths.as_ref().is_some_and(boost_was_set),
                custom: paths.as_ref().is_some_and(custom_was_set),
                floor: paths.as_ref().and_then(fan_floor_was_set).map_or(0, |(_, percent)| percent),
            };
            answer["fan"] = fan_json(&readings, &asked);
        }
        None => answer["error"] = json!(missing.join("; ")),
    }
    answer
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_locked_down_kernel_is_named_instead_of_advising_modprobe() {
        let locked = missing_requirements(false, false, "none [integrity] confidentiality");
        assert_eq!(locked, [LOCKED_DOWN]);
        let open = missing_requirements(false, true, "[none] integrity confidentiality");
        assert_eq!(open, ["acpi_call module not loaded (sudo modprobe acpi_call)"]);
        assert!(missing_requirements(true, true, "none [integrity]").is_empty());
    }

    #[test]
    fn custom_mode_is_named_even_with_a_ready_modes_limits() {
        let readings = SensorReadings {
            cpu_rpm: 0,
            gpu_rpm: 0,
            cpu_temperature: 0,
            board_temperature: 0,
            limits: (75, 85),
            on_ac: true,
        };
        let asked = |custom| fan_json(&readings, &Asked { boost: false, custom, floor: 0 });
        assert_eq!(asked(false)["mode"], "balanced");
        assert_eq!(asked(true)["mode"], "custom");
        assert_eq!(asked(true)["mode_name"], "Custom");
    }
}
