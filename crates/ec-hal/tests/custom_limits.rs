//! Temperature limit and fan switch speed, against the values the vendor
//! service was recorded writing: 0x0786 = 0x87 for "7 degrees under TjMax",
//! 0x0787 = 0x87 for 700 ms, and 0 for either switched off.

use ec_hal::{Command, CustomSettings, FactoryTables, FanTable};

fn tables() -> FactoryTables {
    let table = FanTable::from_bytes([100; 0x60]);
    FactoryTables { turbo: table, gaming: table, office: table }
}

fn settings() -> CustomSettings {
    CustomSettings::official_default(&tables())
}

/// The last value written to `address`, or `None` if it is not written.
fn written(settings: CustomSettings, address: u16) -> Option<u8> {
    let command = Command::Custom(Box::new(settings));
    let steps = ec_hal::build(&command, None).expect("sequence");
    steps.iter().rev().find(|step| step.address == address).map(|step| step.value)
}

#[test]
fn the_default_is_the_vendors_95_degrees_and_no_switch_speed() {
    assert_eq!(written(settings(), 0x0786), Some(0x85));
    assert_eq!(written(settings(), 0x0787), Some(0x00));
}

#[test]
fn a_chosen_limit_is_written_as_degrees_under_tjmax() {
    let mut chosen = settings();
    chosen.temperature_limit = Some(93);
    assert_eq!(written(chosen.clone(), 0x0786), Some(0x87));
    chosen.temperature_limit = None;
    assert_eq!(written(chosen, 0x0786), Some(0x00));
}

#[test]
fn a_fan_switch_speed_is_written_in_hundreds_of_milliseconds() {
    let mut chosen = settings();
    chosen.fan_switch_milliseconds = Some(700);
    assert_eq!(written(chosen, 0x0787), Some(0x87));
}

#[test]
fn values_outside_the_vendors_ranges_are_refused() {
    let outside = [(Some(74), None), (Some(96), None), (None, Some(50)), (None, Some(800))];
    for (limit, switch) in outside {
        let mut chosen = settings();
        chosen.temperature_limit = limit;
        chosen.fan_switch_milliseconds = switch;
        let command = Command::Custom(Box::new(chosen));
        assert!(ec_hal::build(&command, None).is_err(), "{limit:?} {switch:?}");
    }
}
