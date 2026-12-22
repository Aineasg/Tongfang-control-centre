//! What the EC's live power limits say the mode is.

use std::fs::File;
use std::os::unix::fs::FileExt;

use crate::notice::InForce;

pub(crate) const EC_SYS_IO_PATH: &str = "/sys/kernel/debug/ec/ec0/io";

/// PL1 and PL2 in force, two bytes.
const EC_MARKER_OFFSET: u64 = 0x6A;

/// `23 23`: the limits the EC applies on battery.
pub(crate) const BATTERY_MARKER: (u8, u8) = (0x23, 0x23);

/// (power-profiles-daemon name, label for the log).
pub(crate) type Profile = (&'static str, &'static str);

/// One poll's worth of EC state, cheap to compare and copy.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct EcState {
    pub(crate) marker: (u8, u8),
}

/// Battery and custom limits are not a mode the button selects.
pub(crate) fn marker_profile(marker: (u8, u8)) -> Option<Profile> {
    match ec_hal::mode_from_limits(marker) {
        Some("Office") => profile_for(&InForce::Office),
        Some("Gaming") => profile_for(&InForce::Gaming),
        Some("Turbo") => profile_for(&InForce::Turbo),
        _ => None,
    }
}

/// The profile that goes with a chosen mode; custom limits have none.
pub(crate) fn profile_for(mode: &InForce) -> Option<Profile> {
    match mode {
        InForce::Office => Some(("power-saver", "Office")),
        InForce::Gaming => Some(("balanced", "Gaming")),
        InForce::Turbo => Some(("performance", "Turbo")),
        InForce::Custom(_) | InForce::BatterySaver | InForce::Picked(_) => None,
    }
}

/// The profile for a new state, or None when the limits did not change or
/// belong to no known mode (custom limits). At startup, whatever they say.
pub(crate) fn decide_transition(prev: Option<EcState>, cur: EcState) -> Option<(&'static str, &'static str)> {
    if prev == Some(cur) {
        return None;
    }
    marker_profile(cur.marker)
}

pub(crate) fn read_state(ec_io: &File) -> Option<EcState> {
    let mut marker = [0u8; 2];
    ec_io.read_at(&mut marker, EC_MARKER_OFFSET).ok()?;
    Some(EcState { marker: (marker[0], marker[1]) })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An EC window with the given mailbox data byte and live power limits.
    fn window_file(name: &str, mailbox_byte: u8, limits: (u8, u8)) -> File {
        let mut window = [0u8; 256];
        window[0x8D] = mailbox_byte;
        window[0x6A] = limits.0;
        window[0x6B] = limits.1;
        let path = std::env::temp_dir().join(format!("sync-test-{}-{name}", std::process::id()));
        std::fs::write(&path, window).expect("write test window");
        let file = File::open(&path).expect("open test window");
        std::fs::remove_file(&path).expect("remove test window");
        file
    }

    #[test]
    fn a_changing_mailbox_byte_is_not_a_mode_change() {
        // Every EC call leaves its data at 0x8D: 0xA0 is not "Office" there.
        let before = read_state(&window_file("before", 0x00, (0x91, 0x91)));
        for byte in [0xA0, 0x10, 0x00] {
            let after = read_state(&window_file("after", byte, (0x91, 0x91)));
            assert_eq!(decide_transition(before, after.expect("state")), None);
        }
    }

    #[test]
    fn new_power_limits_are_a_mode_change() {
        let turbo = read_state(&window_file("turbo", 0x91, (0x91, 0x91)));
        let office = read_state(&window_file("office", 0x91, (0x2D, 0x2D)));
        let chosen = decide_transition(turbo, office.expect("state"));
        assert_eq!(chosen, Some(("power-saver", "Office")));
    }

    /// Guards against a mix-up like "balanced" landing as "performance".
    #[test]
    fn marker_values_map_to_the_confirmed_profiles() {
        assert_eq!(marker_profile((0x2D, 0x2D)).unwrap().0, "power-saver");
        assert_eq!(marker_profile((0x4B, 0x55)).unwrap().0, "balanced");
        assert_eq!(marker_profile((0x91, 0x91)).unwrap().0, "performance");
        // `23 23` is AC/battery state, not a selectable mode.
        assert!(marker_profile((0x23, 0x23)).is_none());
    }
}
