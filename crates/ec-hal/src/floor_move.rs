//! Moving the slider while its floor is already written: only the fan speeds
//! change, so only they are rewritten, in the vendor's order (table off, write,
//! table on). About 35 writes instead of 215.

use app_config::ec_map::{
    CUSTOM_MODE, CUSTOM_MODE_BIT, CUSTOM_MODE_SECOND, CUSTOM_MODE_SECOND_BIT, FAN_BOOST_BIT,
    FAN_MODE, FAN_TABLE_CONTROL, FAN_TABLE_ON_BIT, FAN_TABLE_START,
};

use crate::{
    ActiveMode, Command, EcError, FactoryTables, Mailbox, Paths, Step, fan_floor_was_set,
};

/// The short write for `command`, or `None` when everything has to be written.
pub(crate) fn steps(
    mailbox: &mut dyn Mailbox,
    command: &Command,
    paths: &Paths,
    tables: Option<&FactoryTables>,
) -> Result<Option<Vec<Step>>, EcError> {
    let (base, table, percent) = match (command, tables) {
        (Command::FanFloor { mode, percent }, Some(tables)) => {
            (ActiveMode::Ready(*mode), tables.for_mode(*mode), *percent)
        }
        (Command::CustomFloor { settings, percent }, _) => {
            (ActiveMode::Custom, &settings.table, *percent)
        }
        _ => return Ok(None),
    };
    // The first temperature step stands for the whole table.
    if !floor_is_on(mailbox, paths, base, table.byte(FAN_TABLE_START))? {
        return Ok(None);
    }
    let table = table.with_minimum_percent(percent);
    let switch = |value| Step { address: FAN_TABLE_CONTROL, value, mask: FAN_TABLE_ON_BIT };
    let mut steps = vec![switch(0)];
    for address in table.duty_addresses() {
        steps.push(Step { address, value: table.byte(address), mask: 0xFF });
    }
    steps.push(switch(FAN_TABLE_ON_BIT));
    steps.push(Step { address: FAN_MODE, value: 0, mask: FAN_BOOST_BIT });
    Ok(Some(steps))
}

/// Asked of the EC, not only of our note: a restart, sleep or another tool may
/// have dropped custom mode or the table.
fn floor_is_on(
    mailbox: &mut dyn Mailbox,
    paths: &Paths,
    base: ActiveMode,
    first_temperature: u8,
) -> Result<bool, EcError> {
    if fan_floor_was_set(paths).map(|(written, _)| written) != Some(base) {
        return Ok(false);
    }
    let custom = mailbox.read(CUSTOM_MODE)? & CUSTOM_MODE_BIT != 0
        && mailbox.read(CUSTOM_MODE_SECOND)? & CUSTOM_MODE_SECOND_BIT != 0;
    Ok(custom && mailbox.read(FAN_TABLE_START)? == first_temperature)
}
