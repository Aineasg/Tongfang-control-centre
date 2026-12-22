//! The window must keep offering "off" for as long as boost was asked for.

mod pretend_ec;

use std::fs;
use std::path::PathBuf;

use app_config::limits::EDITABLE_CURVE_STEPS;
use ec_hal::{Command, CustomSettings, FanSide, Paths, ReadyMode, mode_state, run};
use pretend_ec::PretendEc;

fn scratch_paths(name: &str) -> Paths {
    let folder: PathBuf = std::env::temp_dir().join(format!("boost-{}-{name}", std::process::id()));
    fs::create_dir_all(&folder).expect("scratch folder");
    Paths {
        database: store::Db::at(folder.join("control-center.db")),
        lock: folder.join("ec.lock"),
        boost_flag: folder.join("boost"),
        fan_floor: folder.join("floor"),
        custom_flag: folder.join("custom"),
        button_owned: folder.join("button"),
    }
}

#[test]
fn boost_stays_shown_when_the_ec_drops_its_own_bit() {
    let paths = scratch_paths("dropped");
    let mut ec = PretendEc::new();
    run(&mut ec, &Command::Boost(true), &paths, &mut |_, _| {}).expect("boost on");
    ec.set(0x0751, 0xA0);
    assert!(mode_state(&mut ec, &paths).expect("state").boost);
    run(&mut ec, &Command::Boost(false), &paths, &mut |_, _| {}).expect("boost off");
    assert!(!mode_state(&mut ec, &paths).expect("state").boost);
}

#[test]
fn choosing_a_mode_forgets_boost() {
    let paths = scratch_paths("mode");
    let mut ec = PretendEc::new();
    run(&mut ec, &Command::Boost(true), &paths, &mut |_, _| {}).expect("boost on");
    run(&mut ec, &Command::Mode(ReadyMode::Gaming), &paths, &mut |_, _| {}).expect("gaming");
    assert!(!mode_state(&mut ec, &paths).expect("state").boost);
}

#[test]
fn an_owned_mode_button_stays_owned_through_a_mode_change() {
    let paths = scratch_paths("button");
    let mut ec = PretendEc::new();
    let gaming = Command::Mode(ReadyMode::Gaming);
    run(&mut ec, &gaming, &paths, &mut |_, _| {}).expect("gaming");
    assert_eq!(ec.value(0x0741) & 1, 0, "without the service the controller keeps the button");
    fs::write(&paths.button_owned, "").expect("marker");
    run(&mut ec, &gaming, &paths, &mut |_, _| {}).expect("gaming again");
    assert_eq!(ec.value(0x0741) & 1, 1);
}

/// The vendor's default setup with `percent` at every step of these fans.
fn flat(sides: &[FanSide], percent: u8, separate_fans: bool) -> CustomSettings {
    let mut settings = CustomSettings::official_default(&pretend_ec::made_up_tables());
    settings.separate_fans = separate_fans;
    for &side in sides {
        for step in 0..EDITABLE_CURVE_STEPS {
            settings.table.set_duty_percent(side, step, percent).expect("step");
        }
    }
    settings
}

fn boost_after(name: &str, settings: CustomSettings) -> (bool, bool) {
    let paths = scratch_paths(name);
    let mut ec = PretendEc::new();
    let command = Command::Custom(Box::new(settings));
    run(&mut ec, &command, &paths, &mut |_, _| {}).expect("custom");
    (ec.value(0x0751) & 0x40 != 0, mode_state(&mut ec, &paths).expect("state").boost)
}

#[test]
fn a_profile_at_full_speed_everywhere_uses_fan_boost() {
    let both = [FanSide::Cpu, FanSide::Gpu];
    assert_eq!(boost_after("full", flat(&both, 100, true)), (true, true));
    // With one shared curve the EC follows the CPU's for both fans.
    assert_eq!(boost_after("shared", flat(&[FanSide::Cpu], 100, false)), (true, true));
}

#[test]
fn a_profile_that_is_not_at_full_speed_everywhere_does_not() {
    let both = [FanSide::Cpu, FanSide::Gpu];
    assert_eq!(boost_after("nearly", flat(&both, 99, true)), (false, false));
    assert_eq!(boost_after("one-fan", flat(&[FanSide::Cpu], 100, true)), (false, false));
    let mut quiet_when_cool = flat(&both, 100, true);
    quiet_when_cool.table.set_duty_percent(FanSide::Cpu, 0, 30).expect("step");
    assert_eq!(boost_after("cool", quiet_when_cool), (false, false));
}

#[test]
fn a_full_speed_profile_lets_go_of_boost_for_a_mode_or_a_lower_slider() {
    let settings = Box::new(flat(&[FanSide::Cpu, FanSide::Gpu], 100, true));
    let lower = Command::CustomFloor { settings: settings.clone(), percent: 50 };
    for (name, next) in [("to-mode", Command::Mode(ReadyMode::Office)), ("to-slider", lower)] {
        let paths = scratch_paths(name);
        let mut ec = PretendEc::new();
        run(&mut ec, &Command::Custom(settings.clone()), &paths, &mut |_, _| {}).expect("custom");
        run(&mut ec, &next, &paths, &mut |_, _| {}).expect(name);
        assert_eq!(ec.value(0x0751) & 0x40, 0, "{name}");
        assert!(!mode_state(&mut ec, &paths).expect("state").boost, "{name}");
    }
}
