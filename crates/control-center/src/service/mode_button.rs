//! What the mode button does, and who holds it: Office, Gaming, Turbo, a saved
//! profile, then Office again.

use std::fs;

use app_config::ec_map::{APP_PRESENT, APP_PRESENT_BIT};
use app_config::limits::{BUTTON_PROFILE_ON_BATTERY, BUTTON_PROFILE_ON_MAINS};
use app_core::{CustomSlots, EcDesk};
use ec_hal::{AcpiMailbox, ActiveMode, Command, EcError, Mailbox, Paths, ReadyMode};

use crate::service::custom_profile::apply_saved;
use crate::service::mode_change::{ModeChange, ready_in_force};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stop {
    Ready(ReadyMode),
    Profile(usize),
}

/// Take the button from the controller. Writes only if it does not have it.
pub(crate) fn claim() {
    let result = Paths::standard().and_then(|paths| {
        // First, so that a mode written meanwhile already keeps the button.
        fs::write(&paths.button_owned, "")?;
        set_taken_over(true)
    });
    if let Err(error) = result {
        log::error!("could not take over the mode button: {error}");
    }
}

/// Give the button back. A custom curve needs the same bit, so it stays then.
pub(crate) fn release() {
    let result = Paths::standard().and_then(|paths| {
        let _ = fs::remove_file(&paths.button_owned);
        let state = ec_hal::mode_state(&mut AcpiMailbox, &paths)?;
        let curve_in_use = state.mode == Some(ActiveMode::Custom) || state.minimum_fan_percent > 0;
        if curve_in_use { Ok(()) } else { set_taken_over(false) }
    });
    if let Err(error) = result {
        log::error!("could not give the mode button back: {error}");
    }
}

fn set_taken_over(wanted: bool) -> Result<(), EcError> {
    let mut mailbox = AcpiMailbox;
    let value = mailbox.read(APP_PRESENT)?;
    let new = if wanted { value | APP_PRESENT_BIT } else { value & !APP_PRESENT_BIT };
    if new == value { Ok(()) } else { mailbox.write(APP_PRESENT, new) }
}

/// A press while the controller has the button is left to it: one press, one
/// change. True when this switched the mode.
pub(crate) fn press(desk: &mut EcDesk, change: &mut ModeChange) -> Result<bool, String> {
    let value = AcpiMailbox.read(APP_PRESENT).map_err(|error| error.to_string())?;
    if value & APP_PRESENT_BIT == 0 {
        claim();
        return Ok(false);
    }
    switch(desk, change).map_err(|error| error.to_string())?;
    Ok(true)
}

fn switch(desk: &mut EcDesk, change: &mut ModeChange) -> Result<(), EcError> {
    let current = match change.just_written() {
        Some(mode) => Some(mode),
        // The limits only: `read_sensors` also runs a program, 60 ms per press.
        None => desk.mode_state()?.active(ec_hal::read_limits()),
    };
    let name = if ec_hal::is_on_ac() { BUTTON_PROFILE_ON_MAINS } else { BUTTON_PROFILE_ON_BATTERY };
    let profile = saved_slot(&desk.custom_slots(), name);
    match next_stop(current, profile) {
        Stop::Profile(slot) => apply_saved(slot, desk, change),
        Stop::Ready(mode) => {
            let command = Command::Mode(mode);
            change.starts(ready_in_force(mode));
            let result = desk.run_ec(&command, &mut |_, _| {});
            match &result {
                Ok(()) => change.worked(&command),
                Err(_) => change.failed(),
            }
            result
        }
    }
}

fn saved_slot(slots: &CustomSlots, name: &str) -> Option<usize> {
    let mut named = slots.names.iter().zip(&slots.saved);
    named.position(|(slot_name, saved)| *saved && slot_name.eq_ignore_ascii_case(name))
}

/// `profile` is the slot to use after Turbo; without one the cycle skips it.
fn next_stop(current: Option<ActiveMode>, profile: Option<usize>) -> Stop {
    match current {
        Some(ActiveMode::Ready(ReadyMode::Office)) => Stop::Ready(ReadyMode::Gaming),
        Some(ActiveMode::Ready(ReadyMode::Gaming)) => Stop::Ready(ReadyMode::Turbo),
        Some(ActiveMode::Ready(ReadyMode::Turbo)) => {
            profile.map_or(Stop::Ready(ReadyMode::Office), Stop::Profile)
        }
        Some(ActiveMode::Custom) | None => Stop::Ready(ReadyMode::Office),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ready(mode: ReadyMode) -> Option<ActiveMode> {
        Some(ActiveMode::Ready(mode))
    }

    #[test]
    fn the_button_goes_round_through_the_profile() {
        assert_eq!(next_stop(ready(ReadyMode::Office), Some(3)), Stop::Ready(ReadyMode::Gaming));
        assert_eq!(next_stop(ready(ReadyMode::Gaming), Some(3)), Stop::Ready(ReadyMode::Turbo));
        assert_eq!(next_stop(ready(ReadyMode::Turbo), Some(3)), Stop::Profile(3));
        assert_eq!(next_stop(Some(ActiveMode::Custom), Some(3)), Stop::Ready(ReadyMode::Office));
        assert_eq!(next_stop(ready(ReadyMode::Turbo), None), Stop::Ready(ReadyMode::Office));
    }

    #[test]
    fn only_a_saved_profile_with_that_name_is_used() {
        let slots = CustomSlots {
            names: vec!["Gaming".into(), "battery_mode".into()],
            saved: vec![false, true],
            ..CustomSlots::default()
        };
        assert_eq!(saved_slot(&slots, "Battery_Mode"), Some(1));
        assert_eq!(saved_slot(&slots, "Gaming"), None);
    }
}
