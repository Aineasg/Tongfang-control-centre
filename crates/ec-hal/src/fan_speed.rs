//! What a position of the fan slider means: 0 is Auto, 100 is fan boost, and
//! anything between is "never slower than this" in the current mode. In custom
//! mode that is on top of the user's own curve and limits.

use crate::{ActiveMode, Command, CustomSettings, EcError};

pub const FAN_SPEED_AUTO: u8 = 0;
pub const FAN_SPEED_MAX: u8 = 100;

/// `custom` is what custom mode was last applied with; only custom mode needs it.
pub fn fan_speed_command(
    percent: u8,
    active: Option<ActiveMode>,
    custom: Option<&CustomSettings>,
) -> Result<Command, EcError> {
    if percent > FAN_SPEED_MAX {
        return Err(EcError::Refused(format!("{percent}% is not a fan speed")));
    }
    if percent == FAN_SPEED_MAX {
        return Ok(Command::Boost(true));
    }
    let auto = percent == FAN_SPEED_AUTO;
    match (active, custom) {
        // Writing the mode again puts its own curve back.
        (Some(ActiveMode::Ready(mode)), _) if auto => Ok(Command::Mode(mode)),
        (Some(ActiveMode::Ready(mode)), _) => Ok(Command::FanFloor { mode, percent }),
        (Some(ActiveMode::Custom), Some(settings)) => {
            let settings = Box::new(settings.clone());
            if auto {
                Ok(Command::Custom(settings))
            } else {
                Ok(Command::CustomFloor { settings, percent })
            }
        }
        _ if auto => Ok(Command::Boost(false)),
        (Some(ActiveMode::Custom), None) => {
            Err(EcError::Refused("apply your custom mode once, then set a speed".into()))
        }
        (None, _) => Err(EcError::Refused("choose a mode first".into())),
    }
}
