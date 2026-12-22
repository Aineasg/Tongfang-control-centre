//! The fan slider: a floor under the mode's own curve.

mod pretend_ec;

use std::fs;

use ec_hal::{
    ActiveMode, Command, CustomSettings, FanSide, ModeState, Paths, ReadyMode, apply, build,
    custom_was_set, fan_speed_command, mode_state, run,
};
use pretend_ec::{PretendEc, made_up_tables};

#[test]
fn a_floor_only_ever_speeds_the_fans_up() {
    let factory = made_up_tables().office;
    let floored = factory.with_minimum_percent(60);
    for side in [FanSide::Cpu, FanSide::Gpu] {
        for step in 0..16 {
            let before = factory.duty_percent(side, step);
            assert_eq!(floored.duty_percent(side, step), before.max(60));
            assert_eq!(floored.step_temperature(side, step), factory.step_temperature(side, step));
        }
    }
}

/// On the real laptop a raised curve did nothing in a ready mode; the only
/// written curve that ever moved the fans was in custom mode.
#[test]
fn a_floor_is_written_as_custom_mode_with_the_modes_own_limits() {
    for (mode, limits) in [
        (ReadyMode::Office, [45, 45, 100]),
        (ReadyMode::Gaming, [75, 85, 100]),
        (ReadyMode::Turbo, [145, 145, 145]),
    ] {
        let mut ec = PretendEc::new();
        ec.set(0x0751, 0x40);
        let command = Command::FanFloor { mode, percent: 60 };
        let steps = build(&command, Some(&made_up_tables())).expect("steps");
        apply(&mut ec, &steps, &mut |_, _| {}).expect("apply");
        assert_eq!(ec.value(0x0727) & 0x40, 0x40, "custom mode");
        assert_eq!(ec.value(0x0726) & 0x80, 0x80, "custom mode");
        assert_eq!(ec.value(0x0751) & 0xF0, 0x00, "no ready mode, boost off");
        let written = [ec.value(0x0783), ec.value(0x0784), ec.value(0x0785)];
        assert_eq!(written, limits, "{}", mode.name());
        let floored = made_up_tables().for_mode(mode).with_minimum_percent(60);
        assert_eq!(ec.value(0x0F20), floored.byte(0x0F20));
        assert_eq!(ec.value(0x07C6) & 0x04, 0x04, "the table is followed");
        assert_eq!(ec.value(0x0741) & 0x01, 0x01, "the EC needs this to follow a table");
    }
}

#[test]
fn the_slider_ends_are_auto_and_boost() {
    let turbo = Some(ActiveMode::Ready(ReadyMode::Turbo));
    let command = |percent| fan_speed_command(percent, turbo, None);
    assert_eq!(command(0).expect("auto"), Command::Mode(ReadyMode::Turbo));
    assert_eq!(command(100).expect("max"), Command::Boost(true));
    let floor = Command::FanFloor { mode: ReadyMode::Turbo, percent: 70 };
    assert_eq!(command(70).expect("floor"), floor);
    assert!(command(101).is_err());
    assert!(fan_speed_command(50, None, None).is_err());
}

/// Settings unlike any ready mode's, so a mix-up shows.
fn own_settings() -> CustomSettings {
    let mut settings = CustomSettings::official_default(&made_up_tables());
    settings.pl1_watts = 60;
    settings.table.set_duty_percent(FanSide::Gpu, 3, 35).expect("step");
    settings
}

#[test]
fn custom_mode_takes_a_speed_on_your_own_curve() {
    let custom = Some(ActiveMode::Custom);
    let settings = own_settings();
    let command = |percent| fan_speed_command(percent, custom, Some(&settings)).expect("command");
    assert_eq!(command(0), Command::Custom(Box::new(settings.clone())));
    let floor = Command::CustomFloor { settings: Box::new(settings.clone()), percent: 50 };
    assert_eq!(command(50), floor);
    assert_eq!(command(100), Command::Boost(true));
}

#[test]
fn a_custom_speed_keeps_your_limits_and_stays_custom() {
    let paths = scratch_paths("own");
    let settings = own_settings();
    let floor = |percent| Command::CustomFloor { settings: Box::new(settings.clone()), percent };
    let mut ec = PretendEc::new();
    send(&mut ec, &paths, floor(60));
    assert_eq!(ec.value(0x0783), 60, "your PL1");
    assert_eq!(ec.value(0x0787), 0x81);
    let state = mode_state(&mut ec, &paths).expect("state");
    assert_eq!((state.mode, state.minimum_fan_percent), (Some(ActiveMode::Custom), 60));
    assert!(custom_was_set(&paths));

    ec.writes.clear();
    send(&mut ec, &paths, floor(80));
    assert!(ec.writes.len() <= 36, "{} writes", ec.writes.len());
    let raised = settings.table.with_minimum_percent(80);
    assert_eq!(ec.value(0x0F53), raised.byte(0x0F53));

    send(&mut ec, &paths, Command::Custom(Box::new(settings.clone())));
    assert_eq!(ec.value(0x0F53), 70, "your own step is back");
    assert_eq!(ec.value(0x0787), 0x00);
    assert_eq!(mode_state(&mut ec, &paths).expect("state").minimum_fan_percent, 0);
}

/// The mode button changes the limits but not the register the mode is read from.
#[test]
fn the_live_limits_say_which_mode_is_on() {
    let mut state = ModeState {
        mode: Some(ActiveMode::Ready(ReadyMode::Office)),
        boost: false,
        minimum_fan_percent: 0,
        battery: None,
    };
    assert_eq!(state.active(Some((145, 145))), Some(ActiveMode::Ready(ReadyMode::Turbo)));
    assert_eq!(state.active(Some((35, 35))), state.mode, "on battery the register is all there is");
    assert_eq!(state.active(None), state.mode);
    state.mode = Some(ActiveMode::Custom);
    assert_eq!(state.active(Some((75, 85))), Some(ActiveMode::Custom));
}

#[test]
fn the_floor_is_remembered_until_a_mode_is_chosen() {
    let folder = std::env::temp_dir().join(format!("floor-{}", std::process::id()));
    fs::create_dir_all(&folder).expect("scratch folder");
    let paths = Paths {
        database: store::Db::at(folder.join("control-center.db")),
        lock: folder.join("ec.lock"),
        boost_flag: folder.join("boost"),
        fan_floor: folder.join("floor"),
        custom_flag: folder.join("custom"),
        button_owned: folder.join("button"),
    };
    let mut ec = PretendEc::new();
    let floor = Command::FanFloor { mode: ReadyMode::Gaming, percent: 40 };
    run(&mut ec, &floor, &paths, &mut |_, _| {}).expect("floor");
    let state = mode_state(&mut ec, &paths).expect("state");
    assert_eq!(state.minimum_fan_percent, 40);
    assert_eq!(state.mode, Some(ActiveMode::Ready(ReadyMode::Gaming)), "shown as the mode it came from");
    run(&mut ec, &Command::Mode(ReadyMode::Gaming), &paths, &mut |_, _| {}).expect("auto");
    assert_eq!(mode_state(&mut ec, &paths).expect("state").minimum_fan_percent, 0);
}

fn scratch_paths(name: &str) -> Paths {
    let folder = std::env::temp_dir().join(format!("{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&folder);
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

fn send(ec: &mut PretendEc, paths: &Paths, command: Command) {
    run(ec, &command, paths, &mut |_, _| {}).expect("run");
}

/// The vendor's "fan switch speed": 0x80 = on, the rest is ms / 100.
#[test]
fn a_slider_speed_asks_for_the_fastest_fan_response() {
    let paths = scratch_paths("snap");
    let mut ec = PretendEc::new();
    send(&mut ec, &paths, Command::FanFloor { mode: ReadyMode::Turbo, percent: 50 });
    assert_eq!(ec.value(0x0787), 0x81);
    send(&mut ec, &paths, Command::Mode(ReadyMode::Turbo));
    assert_eq!(ec.value(0x0787), 0x00, "Auto puts the EC's own response back");
}

#[test]
fn moving_the_slider_rewrites_only_the_fan_speeds() {
    let paths = scratch_paths("move");
    let mut ec = PretendEc::new();
    send(&mut ec, &paths, Command::FanFloor { mode: ReadyMode::Turbo, percent: 60 });
    ec.writes.clear();
    send(&mut ec, &paths, Command::FanFloor { mode: ReadyMode::Turbo, percent: 80 });
    assert!(ec.writes.len() <= 36, "{} writes", ec.writes.len());
    let floored = made_up_tables().turbo.with_minimum_percent(80);
    for address in 0x0F00..0x0F60 {
        assert_eq!(ec.value(address), floored.byte(address), "{address:#06x}");
    }
    // The vendor's order: table off, write, table on.
    let table_switch: Vec<u8> = ec
        .writes
        .iter()
        .filter(|(address, _)| *address == 0x07C6)
        .map(|(_, value)| value & 0x04)
        .collect();
    assert_eq!(table_switch, [0x00, 0x04]);
    assert_eq!(ec.value(0x0727) & 0x40, 0x40, "still custom");
}

#[test]
fn a_full_write_follows_when_the_ec_lost_the_floor() {
    let paths = scratch_paths("lost");
    let mut ec = PretendEc::new();
    let floor = Command::FanFloor { mode: ReadyMode::Office, percent: 40 };
    send(&mut ec, &paths, floor.clone());
    ec.set(0x0727, 0x00);
    ec.writes.clear();
    send(&mut ec, &paths, floor.clone());
    assert!(ec.writes.len() > 100, "custom mode was gone");
    ec.set(0x0F00, 0x00);
    ec.writes.clear();
    send(&mut ec, &paths, floor);
    assert!(ec.writes.len() > 100, "the table was gone");
}

#[test]
fn leaving_boost_by_the_slider_turns_boost_off() {
    let paths = scratch_paths("unboost");
    let mut ec = PretendEc::new();
    let floor = Command::FanFloor { mode: ReadyMode::Gaming, percent: 70 };
    send(&mut ec, &paths, floor.clone());
    send(&mut ec, &paths, Command::Boost(true));
    send(&mut ec, &paths, floor);
    assert_eq!(ec.value(0x0751) & 0x40, 0);
    assert!(!mode_state(&mut ec, &paths).expect("state").boost);
}

/// The status display reads this instead of asking the EC every few seconds.
#[test]
fn custom_mode_is_remembered_for_the_status_display() {
    let paths = scratch_paths("custom");
    let mut ec = PretendEc::new();
    let settings = CustomSettings::official_default(&made_up_tables());
    send(&mut ec, &paths, Command::Custom(Box::new(settings)));
    assert!(custom_was_set(&paths));
    send(&mut ec, &paths, Command::Boost(true));
    assert!(custom_was_set(&paths), "boost does not leave custom mode");
    send(&mut ec, &paths, Command::Mode(ReadyMode::Office));
    assert!(!custom_was_set(&paths));
}
