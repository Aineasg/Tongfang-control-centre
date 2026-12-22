//! Every command must write what the vendor service was recorded writing.

mod pretend_ec;

use app_config::limits::CUSTOM_DEFAULT_LIMITS;
use ec_hal::{BatteryMode, Command, CustomSettings, FanSide, ReadyMode, apply, build, factory};
use pretend_ec::{PretendEc, made_up_tables};

/// The writes outside the fan table, in order, as (address, value).
fn settings_writes(ec: &PretendEc) -> Vec<(u16, u8)> {
    ec.writes.iter().copied().filter(|(address, _)| !(0x0F00..0x0F60).contains(address)).collect()
}

fn run(ec: &mut PretendEc, command: Command) {
    let steps = build(&command, Some(&made_up_tables())).expect("steps");
    apply(ec, &steps, &mut |_, _| {}).expect("apply");
}

#[test]
fn office_replays_the_recorded_order_and_loads_its_factory_table() {
    let mut ec = PretendEc::new();
    run(&mut ec, Command::Mode(ReadyMode::Office));
    let expected = [
        (0x0741, 0x01), (0x0744, 0x5F), (0x0751, 0xA0), (0x0727, 0x00), (0x0726, 0x00),
        (0x07C6, 0x00), (0x07C5, 0x00), (0x0783, 0x00), (0x0784, 0x00), (0x0785, 0x00),
        (0x0787, 0x00), (0x07AC, 0x00), (0x0743, 0x00), (0x07C6, 0x04), (0x0741, 0x00),
    ];
    assert_eq!(settings_writes(&ec), expected);
    assert_eq!(ec.writes.len(), 109);
    assert_eq!(ec.value(0x0F00), made_up_tables().office.byte(0x0F00));
}

#[test]
fn shared_bytes_keep_the_bits_the_service_does_not_own() {
    let mut ec = PretendEc::new();
    ec.set(0x0751, 0x08);
    ec.set(0x0727, 0x81);
    run(&mut ec, Command::Mode(ReadyMode::Turbo));
    assert_eq!(ec.value(0x0751), 0x18, "turbo, the other bit kept");
    assert_eq!(ec.value(0x0727), 0x81, "only bit 6 belongs to custom mode");
}

#[test]
fn gaming_leaves_the_battery_setting_alone() {
    let mut ec = PretendEc::new();
    run(&mut ec, Command::Mode(ReadyMode::Gaming));
    assert!(ec.writes.iter().all(|(address, _)| *address != 0x07A6));
    assert_eq!(ec.value(0x0751), 0x00);
    assert_eq!(ec.value(0x0F00), made_up_tables().gaming.byte(0x0F00));
}

#[test]
fn boost_only_changes_its_own_bit() {
    let mut ec = PretendEc::new();
    ec.set(0x0751, 0xA0);
    run(&mut ec, Command::Boost(true));
    assert_eq!(ec.writes, [(0x0751, 0xE0), (0x0727, 0x00), (0x0726, 0x00)]);
    run(&mut ec, Command::Boost(false));
    assert_eq!(ec.value(0x0751), 0xA0);
}

#[test]
fn custom_writes_your_limits_and_curve_with_the_official_sequence() {
    let mut settings = CustomSettings::official_default(&made_up_tables());
    settings.pl1_watts = 45;
    settings.pl2_watts = 55;
    settings.table.set_duty_percent(FanSide::Cpu, 1, 15).expect("valid step");
    let mut ec = PretendEc::new();
    run(&mut ec, Command::Custom(Box::new(settings)));
    assert_eq!([ec.value(0x0783), ec.value(0x0784), ec.value(0x0785)], [45, 55, CUSTOM_DEFAULT_LIMITS.2]);
    assert_eq!(ec.value(0x0727) & 0x40, 0x40, "custom limits switched on");
    assert_eq!(ec.value(0x07C6) & 0x04, 0x04, "fan table switched on last");
    assert_eq!(ec.value(0x0F21), 30, "duty bytes are percent times two");
    assert_eq!(ec.writes.len(), 215);
}

#[test]
fn separate_fan_curves_set_the_split_bit() {
    let mut settings = CustomSettings::official_default(&made_up_tables());
    settings.separate_fans = true;
    let mut ec = PretendEc::new();
    run(&mut ec, Command::Custom(Box::new(settings)));
    assert_eq!(ec.value(0x07C5), 0x80);
}

#[test]
fn battery_modes_use_bits_four_and_five_only() {
    let mut ec = PretendEc::new();
    ec.set(0x07A6, 0x09);
    run(&mut ec, Command::Battery(BatteryMode::Stationary));
    assert_eq!(ec.value(0x07A6), 0x29);
    run(&mut ec, Command::Battery(BatteryMode::Balanced));
    assert_eq!(ec.value(0x07A6), 0x19);
}

#[test]
fn dangerous_settings_are_refused_before_anything_is_written() {
    let good = CustomSettings::official_default(&made_up_tables());
    let mut too_hot = good.clone();
    too_hot.pl1_watts = 200;
    let mut upside_down = good.clone();
    upside_down.pl2_watts = 40;
    let mut silent = good.clone();
    for slot in 0..=10 {
        silent.table.set_duty_percent(FanSide::Cpu, slot, 0).expect("valid step");
    }
    for bad in [too_hot, upside_down, silent] {
        assert!(build(&Command::Custom(Box::new(bad)), Some(&made_up_tables())).is_err());
    }
}

#[test]
fn factory_tables_are_asked_for_as_the_service_does() {
    let mut ec = PretendEc::new();
    let tables = factory::read_all(&mut ec).expect("tables");
    assert_eq!(&ec.writes[..6], [(0x0709, 0x05), (0x0708, 0x01), (0x0741, 0x80),
                                 (0x0F5F, 2), (0x0F5D, 0xFD), (0x0F5E, 0xC9)]);
    assert_eq!(tables, made_up_tables());
}

#[test]
fn a_fan_table_in_use_is_switched_off_before_asking() {
    let mut ec = PretendEc::new();
    ec.set(0x07C6, 0x04);
    factory::read_all(&mut ec).expect("tables");
    assert_eq!(ec.writes[0], (0x07C6, 0x00));
}

#[test]
fn a_failed_read_leaves_the_live_fan_table_as_it_was() {
    let mut ec = PretendEc::new();
    ec.answers = false;
    ec.set(0x07C6, 0x04);
    ec.set(0x0741, 0x81);
    ec.set(0x0F00, 55);
    assert!(factory::read_all(&mut ec).is_err());
    assert_eq!((ec.value(0x07C6), ec.value(0x0741), ec.value(0x0F00)), (0x04, 0x81, 55));
}

#[test]
fn an_ec_that_never_answers_is_an_error() {
    let mut ec = PretendEc::new();
    ec.answers = false;
    assert!(factory::read_all(&mut ec).is_err());
}

/// While bit 0 of 0x0741 is set the EC leaves the mode button to software,
/// so it may only stay set while custom mode needs it for the fan curve.
#[test]
fn a_ready_mode_hands_the_mode_button_back_to_the_ec() {
    for mode in ReadyMode::ALL {
        let mut ec = PretendEc::new();
        ec.set(0x0741, 0x81);
        run(&mut ec, Command::Mode(mode));
        assert_eq!(ec.value(0x0741), 0x80, "{mode:?}");
    }
}

#[test]
fn custom_mode_keeps_telling_the_ec_an_app_is_present() {
    let mut ec = PretendEc::new();
    let settings = CustomSettings::official_default(&made_up_tables());
    run(&mut ec, Command::Custom(Box::new(settings)));
    assert_eq!(ec.value(0x0741) & 0x01, 0x01);
    run(&mut ec, Command::Boost(true));
    run(&mut ec, Command::Battery(BatteryMode::Stationary));
    assert_eq!(ec.value(0x0741) & 0x01, 0x01, "boost and battery leave it alone");
}

#[test]
fn choosing_a_mode_ends_fan_boost() {
    let mut ec = PretendEc::new();
    ec.set(0x0751, 0x40);
    run(&mut ec, Command::Mode(ReadyMode::Office));
    assert_eq!(ec.value(0x0751), 0xA0);
}
