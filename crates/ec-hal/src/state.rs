//! Which mode, boost and battery setting the EC holds now.

use app_config::ec_map::{
    BATTERY_MODE, BATTERY_MODE_BITS, CUSTOM_MODE, CUSTOM_MODE_BIT, CUSTOM_MODE_SECOND,
    CUSTOM_MODE_SECOND_BIT, FAN_BOOST_BIT, FAN_MODE, FAN_MODE_GAMING, FAN_MODE_OFFICE,
    FAN_MODE_PROFILE_BITS, FAN_MODE_TURBO,
};

use crate::{BatteryMode, EcError, Mailbox, ReadyMode, mode_from_limits};

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ActiveMode {
    Ready(ReadyMode),
    Custom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ModeState {
    /// `None` when the bytes match no mode the vendor app writes.
    pub mode: Option<ActiveMode>,
    pub boost: bool,
    /// What the fan slider last asked for, 0 when the mode's own curve is on.
    pub minimum_fan_percent: u8,
    pub battery: Option<BatteryMode>,
}

impl ModeState {
    /// The mode in force. The mode button changes the live power limits but not
    /// the register read here, so the limits win outside custom mode.
    pub fn active(&self, limits: Option<(u8, u8)>) -> Option<ActiveMode> {
        if self.mode == Some(ActiveMode::Custom) {
            return self.mode;
        }
        let named = limits.and_then(mode_from_limits);
        let ready = ReadyMode::ALL.into_iter().find(|mode| Some(mode.name()) == named);
        ready.map(ActiveMode::Ready).or(self.mode)
    }
}

/// Four register reads; call it after a change, not on every poll.
pub fn read_mode_state(mailbox: &mut dyn Mailbox) -> Result<ModeState, EcError> {
    let fan_mode = mailbox.read(FAN_MODE)?;
    let custom = mailbox.read(CUSTOM_MODE)? & CUSTOM_MODE_BIT != 0
        && mailbox.read(CUSTOM_MODE_SECOND)? & CUSTOM_MODE_SECOND_BIT != 0;
    let battery_bits = mailbox.read(BATTERY_MODE)? & BATTERY_MODE_BITS;

    let ready = match fan_mode & FAN_MODE_PROFILE_BITS {
        FAN_MODE_OFFICE => Some(ReadyMode::Office),
        FAN_MODE_GAMING => Some(ReadyMode::Gaming),
        FAN_MODE_TURBO => Some(ReadyMode::Turbo),
        _ => None,
    };
    let mode = if custom { Some(ActiveMode::Custom) } else { ready.map(ActiveMode::Ready) };
    Ok(ModeState {
        mode,
        boost: fan_mode & FAN_BOOST_BIT != 0,
        // Not in the EC in any readable form; `control` fills it in.
        minimum_fan_percent: 0,
        battery: BatteryMode::ALL.into_iter().find(|mode| mode.bits() == battery_bits),
    })
}
