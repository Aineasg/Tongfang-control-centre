//! Read-only values: fan speeds and power limits, temperatures and the power supply.
//! Nothing here sends a mailbox command.
//!
//! Each EC byte costs the kernel milliseconds of waiting, so only the bytes
//! that are shown are read, never the whole 256-byte window.

use std::fs::{self, File};
use std::os::unix::fs::FileExt;
use std::path::Path;
use std::process::Command;

use app_config::ec_map::{
    WINDOW_CPU_RPM_HIGH, WINDOW_CPU_RPM_LOW, WINDOW_GPU_RPM_HIGH, WINDOW_GPU_RPM_LOW, WINDOW_PL1,
    WINDOW_PL2,
};

const WINDOW_PATH: &str = "/sys/kernel/debug/ec/ec0/io";
const POWER_SUPPLY_PATH: &str = "/sys/class/power_supply";

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SensorReadings {
    pub cpu_rpm: u16,
    pub gpu_rpm: u16,
    /// Degrees; 0 when unavailable.
    pub cpu_temperature: i32,
    pub board_temperature: i32,
    /// The CPU power limits in force now, in watts: PL1, PL2.
    pub limits: (u8, u8),
    pub on_ac: bool,
}

pub fn read_sensors() -> Option<SensorReadings> {
    let live = read_live_bytes(Path::new(WINDOW_PATH))?;
    let (cpu_temperature, board_temperature) = read_temperatures();
    Some(SensorReadings {
        cpu_rpm: live.cpu_rpm,
        gpu_rpm: live.gpu_rpm,
        cpu_temperature,
        board_temperature,
        limits: live.limits,
        on_ac: is_on_ac(),
    })
}

/// PL1 and PL2 in force, without running `sensors`.
pub fn read_limits() -> Option<(u8, u8)> {
    let window = open_window(Path::new(WINDOW_PATH))?;
    Some((read_byte(&window, WINDOW_PL1)?, read_byte(&window, WINDOW_PL2)?))
}

/// The few window bytes the app shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct LiveBytes {
    cpu_rpm: u16,
    gpu_rpm: u16,
    limits: (u8, u8),
}

/// `None` when the window cannot be opened (see system/README.md).
fn open_window(path: &Path) -> Option<File> {
    match File::open(path) {
        Ok(file) => Some(file),
        Err(error) => {
            log::debug!("cannot open {}: {error}", path.display());
            None
        }
    }
}

fn read_byte(window: &File, offset: usize) -> Option<u8> {
    let mut byte = [0_u8];
    window.read_exact_at(&mut byte, offset as u64).ok()?;
    Some(byte[0])
}

fn read_live_bytes(path: &Path) -> Option<LiveBytes> {
    let window = open_window(path)?;
    let pair = |high, low| Some((read_byte(&window, high)?, read_byte(&window, low)?));
    let cpu = pair(WINDOW_CPU_RPM_HIGH, WINDOW_CPU_RPM_LOW)?;
    let gpu = pair(WINDOW_GPU_RPM_HIGH, WINDOW_GPU_RPM_LOW)?;
    Some(LiveBytes {
        cpu_rpm: u16::from_be_bytes([cpu.0, cpu.1]),
        gpu_rpm: u16::from_be_bytes([gpu.0, gpu.1]),
        limits: pair(WINDOW_PL1, WINDOW_PL2)?,
    })
}

/// Name the mode from the limits in force. Custom limits have no name.
pub fn mode_from_limits(limits: (u8, u8)) -> Option<&'static str> {
    match limits {
        (0x23, 0x23) => Some("Battery"),
        (0x2D, 0x2D) => Some("Office"),
        (0x91, 0x91) => Some("Turbo"),
        // Gaming is 75/85 W; 43 W has also been seen for PL1.
        (0x2B, _) | (0x4B, _) => Some("Gaming"),
        _ => None,
    }
}

/// True when no power supply says otherwise.
pub fn is_on_ac() -> bool {
    let Ok(entries) = fs::read_dir(POWER_SUPPLY_PATH) else {
        return true;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if (name.starts_with("AC") || name.starts_with("ADP"))
            && let Ok(online) = fs::read_to_string(entry.path().join("online")) {
                return online.trim() == "1";
            }
    }
    true
}

fn read_temperatures() -> (i32, i32) {
    match Command::new("sensors").output() {
        Ok(output) if output.status.success() => {
            parse_temperatures(&String::from_utf8_lossy(&output.stdout))
        }
        _ => (0, 0),
    }
}

/// (CPU, board) from `sensors` output. CPU is "Package id 0" (or AMD's "Tdie");
/// board is `temp1` of the first chip named like a mainboard.
fn parse_temperatures(text: &str) -> (i32, i32) {
    let (mut package, mut tdie, mut board) = (0, 0, 0);
    for block in text.split("\n\n") {
        let mut lines = block.lines();
        let Some(header) = lines.next() else { continue };
        let header = header.to_lowercase();
        let is_board = ["acpitz", "mobo", "board"].iter().any(|word| header.contains(word));
        for line in lines {
            if package == 0 && line.to_lowercase().contains("package id 0") {
                package = whole_degrees(line).unwrap_or(0);
            } else if tdie == 0 && line.contains("Tdie") {
                tdie = whole_degrees(line).unwrap_or(0);
            }
            if is_board && board == 0 && line.trim_start().starts_with("temp1") {
                board = whole_degrees(line).unwrap_or(0);
            }
        }
    }
    (if package != 0 { package } else { tdie }, board)
}

/// The number between the first `+` and the decimal point.
fn whole_degrees(line: &str) -> Option<i32> {
    let (_, after_plus) = line.split_once('+')?;
    let (digits, _) = after_plus.split_once('.')?;
    digits.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fan_rpms_come_from_the_tachometer_bytes_high_byte_first() {
        // EC page 0x0400 offsets 0x60..0x6F from a saved dump of this machine.
        let mut window = vec![0_u8; 256];
        window[0x60..0x70].copy_from_slice(&[
            0x00, 0x44, 0x80, 0x0f, 0x09, 0x37, 0x00, 0x00, 0x00, 0x00, 0x2d, 0x2d, 0x09, 0x79,
            0x00, 0x64,
        ]);
        let path = std::env::temp_dir().join(format!("sensors-test-{}", std::process::id()));
        std::fs::write(&path, window).expect("write test window");
        let live = read_live_bytes(&path);
        std::fs::remove_file(&path).expect("remove test window");
        let expected = LiveBytes { cpu_rpm: 2359, gpu_rpm: 2425, limits: (45, 45) };
        assert_eq!(live, Some(expected));
    }

    #[test]
    fn temperatures_are_read_from_sensors_output() {
        let text = "coretemp-isa-0000\nAdapter: ISA\nPackage id 0:  +47.0 C  (high = +100.0 C)\n\n\
                    acpitz-acpi-0\nAdapter: ACPI\ntemp1:        +27.8 C\n";
        assert_eq!(parse_temperatures(text), (47, 27));
        assert_eq!(parse_temperatures(""), (0, 0));
    }

    #[test]
    fn modes_are_named_from_the_limits_in_force() {
        assert_eq!(mode_from_limits((45, 45)), Some("Office"));
        assert_eq!(mode_from_limits((145, 145)), Some("Turbo"));
        assert_eq!(mode_from_limits((75, 85)), Some("Gaming"));
        assert_eq!(mode_from_limits((45, 55)), None);
    }
}
