//! Turns a command into the exact list of writes, without touching hardware.

use app_config::ec_map::{
    APP_PRESENT, APP_PRESENT_BIT, BATTERY_MODE, BATTERY_MODE_BITS, FAN_BOOST_BIT, FAN_MODE,
    FAN_SWITCH_SPEED, FAN_SWITCH_SPEED_ON, FAN_TABLE_LENGTH, FAN_TABLE_START, PL1, PL2, PL4,
    SPLIT_FAN_TABLES, SPLIT_FAN_TABLES_BIT, TEMPERATURE_LIMIT, TEMPERATURE_LIMIT_ON, owned_bits,
};
use app_config::limits::{
    CPU_MAXIMUM_CELSIUS, FAN_SWITCH_RANGE, FAN_SWITCH_STEP_MILLISECONDS, PL1_RANGE, PL2_RANGE,
    PL4_RANGE, SLIDER_FAN_SWITCH_MILLISECONDS, TEMPERATURE_LIMIT_RANGE,
};

use crate::recording::{self, Recording};
use crate::{Command, CustomSettings, EcError, FactoryTables, FanTable, ReadyMode};

/// Write `value` to `address`, changing only the bits in `mask`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Step {
    pub address: u16,
    pub value: u8,
    pub mask: u8,
}

/// `tables` may be `None` only for commands that load no fan table.
pub fn build(command: &Command, tables: Option<&FactoryTables>) -> Result<Vec<Step>, EcError> {
    let mut steps = Vec::new();
    match command {
        Command::Mode(mode) => {
            steps.push(app_present(true));
            push_mode(&mut steps, *mode, require(tables)?.for_mode(*mode))?;
            // Otherwise the mode button stops working.
            steps.push(app_present(false));
        }
        Command::Custom(settings) => {
            // Stays set: the fan curve needs it until a ready mode is chosen.
            steps.push(app_present(true));
            push_custom(&mut steps, settings)?;
            // Last, because the custom sequence itself ends boost.
            if settings.wants_fan_boost() {
                push_boost(&mut steps, true)?;
            }
        }
        Command::Boost(on) => push_boost(&mut steps, *on)?,
        Command::FanFloor { mode, percent } => {
            let table = *require(tables)?.for_mode(*mode);
            let settings = CustomSettings::with_limits(mode.limits(), table);
            push_floor(&mut steps, settings, *percent)?;
        }
        Command::CustomFloor { settings, percent } => {
            push_floor(&mut steps, (**settings).clone(), *percent)?;
        }
        Command::Battery(mode) => {
            steps.push(Step { address: BATTERY_MODE, value: mode.bits(), mask: BATTERY_MODE_BITS });
        }
    }
    Ok(steps)
}

fn app_present(present: bool) -> Step {
    let value = if present { APP_PRESENT_BIT } else { 0 };
    Step { address: APP_PRESENT, value, mask: APP_PRESENT_BIT }
}

/// Custom mode with no fan duty under `percent`, and fans that move fast.
fn push_floor(
    steps: &mut Vec<Step>,
    mut settings: CustomSettings,
    percent: u8,
) -> Result<(), EcError> {
    if percent == 0 || percent >= 100 {
        return Err(EcError::Refused(format!("a fan floor is 1-99%, not {percent}%")));
    }
    settings.table = settings.table.with_minimum_percent(percent);
    // Stays set: the EC only follows a changed curve for an app.
    steps.push(app_present(true));
    push_custom(steps, &settings)?;
    steps.push(fast_fans());
    Ok(())
}

fn fast_fans() -> Step {
    let value = fan_switch_byte(Some(SLIDER_FAN_SWITCH_MILLISECONDS));
    Step { address: FAN_SWITCH_SPEED, value, mask: 0xFF }
}

/// The EC counts the speed in hundreds of milliseconds.
fn fan_switch_byte(milliseconds: Option<u16>) -> u8 {
    milliseconds.map_or(0, |speed| {
        FAN_SWITCH_SPEED_ON | (speed / FAN_SWITCH_STEP_MILLISECONDS) as u8
    })
}

/// The EC takes the limit as degrees under the CPU's maximum.
fn temperature_limit_byte(limit: Option<u8>) -> u8 {
    limit.map_or(0, |celsius| {
        TEMPERATURE_LIMIT_ON | CPU_MAXIMUM_CELSIUS.saturating_sub(celsius)
    })
}

fn require(tables: Option<&FactoryTables>) -> Result<&FactoryTables, EcError> {
    tables.ok_or_else(|| EcError::FactoryTables("this mode needs them".into()))
}

fn is_table_address(address: u16) -> bool {
    let end = FAN_TABLE_START + FAN_TABLE_LENGTH as u16;
    (FAN_TABLE_START..end).contains(&address)
}

/// One recorded write; table bytes come from `table`, not from the recording.
fn recorded_step(address: u16, recorded: u8, table: &FanTable) -> Step {
    let value = if is_table_address(address) { table.byte(address) } else { recorded };
    Step { address, value, mask: owned_bits(address) }
}

fn push_mode(steps: &mut Vec<Step>, mode: ReadyMode, table: &FanTable) -> Result<(), EcError> {
    let recording = match mode {
        ReadyMode::Office => Recording::Office,
        ReadyMode::Gaming => Recording::Gaming,
        ReadyMode::Turbo => Recording::Turbo,
    };
    for (address, value) in recording::writes(recording)? {
        // Gaming was recorded at the service's start-up, which also restores
        // the saved battery setting. That is not part of the mode.
        if address == BATTERY_MODE {
            continue;
        }
        steps.push(recorded_step(address, value, table));
    }
    Ok(())
}

fn push_custom(steps: &mut Vec<Step>, settings: &CustomSettings) -> Result<(), EcError> {
    check_custom(settings)?;
    for (address, recorded) in recording::writes(Recording::Custom)? {
        let value = match address {
            PL1 => settings.pl1_watts,
            PL2 => settings.pl2_watts,
            PL4 => settings.pl4_watts,
            TEMPERATURE_LIMIT => temperature_limit_byte(settings.temperature_limit),
            FAN_SWITCH_SPEED => fan_switch_byte(settings.fan_switch_milliseconds),
            SPLIT_FAN_TABLES if settings.separate_fans => SPLIT_FAN_TABLES_BIT,
            _ => recorded,
        };
        steps.push(recorded_step(address, value, &settings.table));
    }
    Ok(())
}

fn check_custom(settings: &CustomSettings) -> Result<(), EcError> {
    let limits = [
        ("PL1", settings.pl1_watts, PL1_RANGE),
        ("PL2", settings.pl2_watts, PL2_RANGE),
        ("PL4", settings.pl4_watts, PL4_RANGE),
    ];
    for (name, watts, (lowest, highest)) in limits {
        if watts < lowest || watts > highest {
            return Err(EcError::Refused(format!("{name} {watts} W is outside {lowest}-{highest} W")));
        }
    }
    if settings.pl1_watts > settings.pl2_watts || settings.pl2_watts > settings.pl4_watts {
        return Err(EcError::Refused("the limits must satisfy PL1 <= PL2 <= PL4".into()));
    }
    check_extras(settings)?;
    settings.table.check_curve()
}

fn check_extras(settings: &CustomSettings) -> Result<(), EcError> {
    let (coolest, hottest) = TEMPERATURE_LIMIT_RANGE;
    if let Some(celsius) = settings.temperature_limit
        && !(coolest..=hottest).contains(&celsius)
    {
        let range = format!("{coolest}-{hottest} C");
        return Err(EcError::Refused(format!("temperature limit {celsius} C is outside {range}")));
    }
    let (fastest, slowest) = FAN_SWITCH_RANGE;
    if let Some(speed) = settings.fan_switch_milliseconds
        && !(fastest..=slowest).contains(&speed)
    {
        let range = format!("{fastest}-{slowest} ms");
        return Err(EcError::Refused(format!("fan switch speed {speed} ms is outside {range}")));
    }
    Ok(())
}

/// The recording is "boost on"; "off" is the same writes with the bit clear.
/// The other two bytes have no owned bits, so they are written back unchanged.
fn push_boost(steps: &mut Vec<Step>, on: bool) -> Result<(), EcError> {
    for (address, _) in recording::writes(Recording::Boost)? {
        let step = if address == FAN_MODE {
            let value = if on { FAN_BOOST_BIT } else { 0 };
            Step { address, value, mask: FAN_BOOST_BIT }
        } else {
            Step { address, value: 0, mask: 0 }
        };
        steps.push(step);
    }
    Ok(())
}
