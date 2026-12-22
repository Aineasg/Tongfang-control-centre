//! The hotkeys software has to act on. The keyboard light keys always arrive as
//! a WMI event; the mode button does while a Control Center has taken it over
//! (custom mode, or a held fan speed). Nothing in the kernel handles either.

use std::sync::mpsc;

use crate::{acpi, hotkeys_socket};

/// The firmware device that raises hotkey events, and its notify number.
const WMI_DEVICE_PATH: &str = "\\_SB.AMW0";
const EVENT_NOTIFY_ID: u32 = 0xD2;
/// From the kernel's `uniwill-wmi.h`; all three seen on this laptop.
const MODE_BUTTON: u32 = 0xB0;
const KEY_LIGHT_DOWN: u32 = 0xB1;
const KEY_LIGHT_UP: u32 = 0xB2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hotkey {
    ModeButton,
    LightDown,
    LightUp,
}

/// Describe every hotkey notification to `say`, for finding out what a key
/// sends. `with_codes` also asks the firmware which key it was.
pub fn watch_events(with_codes: bool, say: &mut dyn FnMut(String)) -> std::io::Result<()> {
    let link = hotkeys_socket::open()?;
    loop {
        let event = link.next_event()?;
        let mut line = format!("class {} notify {:#04x}", event.class, event.number);
        if with_codes && is_hotkey(&event) {
            let command = format!("{WMI_DEVICE_PATH}._WED {EVENT_NOTIFY_ID:#x}");
            match acpi::acpi_call_raw(&command) {
                Ok(reply) => line += &format!(" key {}", reply.trim_matches('\0').trim()),
                Err(error) => line += &format!(" (key not read: {error})"),
            }
        }
        say(line);
    }
}

/// One `Hotkey` for each press, until the receiver is dropped.
pub fn watch_hotkeys() -> std::io::Result<mpsc::Receiver<Hotkey>> {
    let link = hotkeys_socket::open()?;
    let (sender, receiver) = mpsc::channel();
    std::thread::Builder::new().name("hotkeys".into()).spawn(move || {
        loop {
            match link.next_event() {
                Ok(event) if is_hotkey(&event) => {
                    let Some(key) = read_key() else { continue };
                    if sender.send(key).is_err() {
                        return;
                    }
                }
                Ok(_) => {}
                Err(error) => {
                    log::error!("the hotkeys are no longer watched: {error}");
                    return;
                }
            }
        }
    })?;
    Ok(receiver)
}

fn is_hotkey(event: &hotkeys_socket::AcpiEvent) -> bool {
    event.class == "wmi" && event.number == EVENT_NOTIFY_ID
}

/// Ask the firmware which key it was. A read: nothing changes.
fn read_key() -> Option<Hotkey> {
    let command = format!("{WMI_DEVICE_PATH}._WED {EVENT_NOTIFY_ID:#x}");
    match acpi::acpi_call_raw(&command) {
        Ok(reply) => parse_key(&reply),
        Err(error) => {
            log::warn!("could not read which key was pressed: {error}");
            None
        }
    }
}

fn parse_key(reply: &str) -> Option<Hotkey> {
    let text = reply.trim_matches(|c: char| c == '\0' || c.is_whitespace());
    match u32::from_str_radix(text.strip_prefix("0x")?, 16).ok()? {
        MODE_BUTTON => Some(Hotkey::ModeButton),
        KEY_LIGHT_DOWN => Some(Hotkey::LightDown),
        KEY_LIGHT_UP => Some(Hotkey::LightUp),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_three_keys_are_recognised() {
        assert_eq!(parse_key("0xb1\0"), Some(Hotkey::LightDown));
        assert_eq!(parse_key("0xb2\n"), Some(Hotkey::LightUp));
        assert_eq!(parse_key("0xb0"), Some(Hotkey::ModeButton));
        assert_eq!(parse_key("0xb9"), None);
        assert_eq!(parse_key("Error: AE_NOT_FOUND"), None);
    }
}
