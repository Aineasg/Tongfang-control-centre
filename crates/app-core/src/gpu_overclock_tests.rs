use super::*;

const YOURS: ClockOffsets = ClockOffsets { core_mhz: 130, memory_mhz: 1500 };
const TURBO: ClockOffsets = ClockOffsets { core_mhz: 150, memory_mhz: 1500 };
const PROFILE: ClockOffsets = ClockOffsets { core_mhz: 100, memory_mhz: 520 };

#[test]
fn turbo_oc_raises_the_core_and_keeps_your_memory() {
    let plan = plan(None, YOURS, Wanted::Turbo);
    assert_eq!(plan.write, Some(TURBO));
    assert_eq!(plan.change, Some(Change { before: YOURS, ours: TURBO }));
}

#[test]
fn leaving_puts_back_what_you_had() {
    let change = Change { before: YOURS, ours: TURBO };
    let plan = plan(Some(change), TURBO, Wanted::Nothing);
    assert_eq!((plan.write, plan.change), (Some(YOURS), None));
}

#[test]
fn from_one_override_to_another_the_original_is_remembered() {
    let change = Change { before: YOURS, ours: PROFILE };
    let plan = plan(Some(change), PROFILE, Wanted::Turbo);
    assert_eq!(plan.write, Some(TURBO));
    assert_eq!(plan.change, Some(Change { before: YOURS, ours: TURBO }));
}

#[test]
fn an_offset_you_changed_yourself_since_is_left_alone() {
    let change = Change { before: YOURS, ours: TURBO };
    let now = ClockOffsets { core_mhz: 160, memory_mhz: 1000 };
    let plan = plan(Some(change), now, Wanted::Nothing);
    assert_eq!((plan.write, plan.change), (None, None));
}

#[test]
fn nothing_is_written_when_it_is_already_so() {
    let change = Change { before: YOURS, ours: TURBO };
    let again = plan(Some(change), TURBO, Wanted::Turbo);
    assert_eq!((again.write, again.change), (None, Some(change)));
    let same = plan(None, YOURS, Wanted::Profile(YOURS));
    assert_eq!((same.write, same.change), (None, None));
}

#[test]
fn a_damaged_record_is_an_error() {
    let path = std::env::temp_dir().join(format!("gpu-{}.db", std::process::id()));
    let db = Db::at(&path);
    db.write(NAME, "not json").expect("write");
    assert!(load(&db).is_err());
    std::fs::remove_file(path).expect("remove");
}
