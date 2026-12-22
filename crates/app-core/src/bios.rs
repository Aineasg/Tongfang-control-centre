//! The hidden firmware settings. Reading needs no rights and changes nothing;
//! the one change offered goes through a root helper that asks for a password.

use std::fs;
use std::path::Path;
use std::process::Command;

use app_config::bios_map::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct BiosSettings {
    /// Each is `None` when the firmware says it does not offer the setting.
    pub oc_menu_shown: Option<bool>,
    pub memory_overclock: Option<bool>,
    /// (now, largest) in millivolts.
    pub voltage_offset: Option<(u16, u16)>,
    pub power_on_with_ac: Option<bool>,
    pub color_calibration: bool,
}

pub fn read_bios_settings() -> Result<BiosSettings, String> {
    let content = fs::read(BIOS_VARIABLE)
        .map_err(|error| format!("cannot read the firmware settings: {error}"))?;
    parse(&content)
}

fn parse(content: &[u8]) -> Result<BiosSettings, String> {
    if content.len() != BIOS_ATTRIBUTE_LENGTH + BIOS_DATA_LENGTH {
        return Err(format!("the firmware settings have an unknown size ({} bytes)", content.len()));
    }
    let data = &content[BIOS_ATTRIBUTE_LENGTH..];
    let supported = |offset: usize| data[offset] == 1;
    let word = |offset: usize| u16::from_le_bytes([data[offset], data[offset + 1]]);
    Ok(BiosSettings {
        oc_menu_shown: supported(OC_MENU_SUPPORT).then(|| data[OC_MENU_SWITCH] == 1),
        memory_overclock: supported(MEMORY_OVERCLOCK_SUPPORT)
            .then(|| data[MEMORY_OVERCLOCK_SWITCH] == 1),
        voltage_offset: supported(VOLTAGE_OFFSET_SUPPORT)
            .then(|| (word(VOLTAGE_OFFSET_VALUE), word(VOLTAGE_OFFSET_MAXIMUM))),
        power_on_with_ac: supported(AC_RECOVERY_SUPPORT).then(|| data[AC_RECOVERY_STATUS] == 1),
        color_calibration: supported(COLOR_CALIBRATION_SUPPORT),
    })
}

pub fn oc_menu_helper_installed() -> bool {
    Path::new(OC_MENU_HELPER).is_file()
}

/// Blocks until the password dialog is answered.
pub fn set_oc_menu(shown: bool) -> Result<(), String> {
    ec_hal::model::check_this_machine().map_err(|error| error.to_string())?;
    let word = if shown { "on" } else { "off" };
    let output = Command::new("pkexec")
        .arg(OC_MENU_HELPER)
        .arg(word)
        .output()
        .map_err(|error| format!("cannot start pkexec: {error}"))?;
    if output.status.success() {
        return Ok(());
    }
    let said = String::from_utf8_lossy(&output.stderr);
    let said = said.trim();
    Err(if said.is_empty() { "not authorised".to_string() } else { said.to_string() })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn variable(bytes: &[(usize, u8)]) -> Vec<u8> {
        let mut content = vec![0; BIOS_ATTRIBUTE_LENGTH + BIOS_DATA_LENGTH];
        for &(offset, value) in bytes {
            content[BIOS_ATTRIBUTE_LENGTH + offset] = value;
        }
        content
    }

    #[test]
    fn only_offered_settings_are_reported() {
        let settings = parse(&variable(&[(0x6E, 1), (0x6F, 1), (0x6D, 1), (0x3C, 100), (0x5F, 1)]))
            .expect("settings");
        assert_eq!(settings.oc_menu_shown, Some(true));
        assert_eq!(settings.voltage_offset, Some((0, 100)));
        assert_eq!(settings.memory_overclock, None);
        assert_eq!(settings.power_on_with_ac, None, "status without support means nothing");
    }

    #[test]
    fn another_layout_is_refused() {
        assert!(parse(&[0; 100]).is_err());
    }
}
