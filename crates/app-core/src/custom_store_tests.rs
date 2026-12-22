use std::fs;

use super::*;
use ec_hal::FanTable;

fn tables() -> FactoryTables {
    let table = FanTable::from_bytes([100; 0x60]);
    FactoryTables { turbo: table, gaming: table, office: table }
}

/// A database of its own for one test.
fn scratch_db(name: &str) -> Db {
    let db = std::env::temp_dir().join(format!("custom-{}-{name}.db", std::process::id()));
    let _ = fs::remove_file(&db);
    Db::at(db)
}

fn versions(db: &Db, slot: usize) -> usize {
    read_store(db).expect("store").slots[slot].versions.len()
}

fn discard(db: &Db) {
    fs::remove_file(db.path()).expect("remove");
}

#[test]
fn every_save_is_kept_and_the_newest_is_loaded() {
    let db = scratch_db("history");
    let mut settings = CustomSettings::official_default(&tables());
    save_to(&db, None, &settings, Gpu::Keep).expect("first save");
    settings.pl1_watts = 60;
    settings.temperature_limit = None;
    settings.fan_switch_milliseconds = Some(300);
    settings.table.set_duty_percent(FanSide::Gpu, 3, 45).expect("step");
    save_to(&db, None, &settings, Gpu::Keep).expect("second save");
    save_to(&db, None, &settings, Gpu::Keep).expect("unchanged save");
    assert_eq!(versions(&db, 0), 2);
    assert_eq!(load_from(&db, &tables()), settings);
    discard(&db);
}

#[test]
fn each_slot_keeps_its_own_setup_and_name() {
    let db = scratch_db("slots");
    let first = CustomSettings::official_default(&tables());
    save_to(&db, None, &first, Gpu::Keep).expect("save");
    rename_in(&db, 2, "  Gaming  ").expect("rename");
    assert_eq!(slots_in(&db, None).selected, 0, "renaming selects nothing");
    let mut third = first.clone();
    third.pl1_watts = 90;
    third.pl2_watts = 95;
    save_to(&db, Some(2), &third, Gpu::Keep).expect("save");
    let slots = slots_in(&db, Some(&tables()));
    assert_eq!((slots.selected, slots.names[2].as_str()), (2, "Gaming"));
    assert_eq!(slots.setups.len(), CUSTOM_SLOTS);
    assert_eq!((&slots.setups[0], &slots.setups[2]), (&first, &third));
    assert_eq!(load_from(&db, &tables()), third);
    assert!(save_to(&db, Some(CUSTOM_SLOTS), &first, Gpu::Keep).is_err());
    assert!(rename_in(&db, 0, "   ").is_err());
    assert!(rename_in(&db, CUSTOM_SLOTS, "x").is_err());
    discard(&db);
}

#[test]
fn a_save_from_before_slots_moves_to_the_first_one() {
    let db = scratch_db("old");
    let old = r#"{"versions":[{"pl1_watts":70,"pl2_watts":80,"pl4_watts":100,
        "separate_fans":false,"cpu_duty":[],"gpu_duty":[]}]}"#;
    db.write(NAME, old).expect("write");
    let loaded = load_from(&db, &tables());
    assert_eq!((loaded.pl1_watts, loaded.temperature_limit), (70, Some(95)));
    save_to(&db, None, &CustomSettings::official_default(&tables()), Gpu::Keep).expect("save");
    assert_eq!(versions(&db, 0), 2);
    discard(&db);
}

#[test]
fn a_damaged_save_is_left_alone() {
    let db = scratch_db("damaged");
    db.write(NAME, "not json").expect("write");
    let settings = CustomSettings::official_default(&tables());
    assert!(save_to(&db, None, &settings, Gpu::Keep).is_err());
    assert!(rename_in(&db, 0, "name").is_err());
    assert_eq!(db.read(NAME).expect("read").as_deref(), Some("not json"));
    assert_eq!(load_from(&db, &tables()), settings);
    discard(&db);
}

#[test]
fn a_profiles_gpu_offsets_stay_with_it() {
    let db = scratch_db("gpu");
    let settings = CustomSettings::official_default(&tables());
    let offsets = ClockOffsets { core_mhz: 100, memory_mhz: 500 };
    save_to(&db, Some(1), &settings, Gpu::Set(Some(offsets))).expect("save");
    save_to(&db, None, &settings, Gpu::Keep).expect("fan slider save");
    assert_eq!(slots_in(&db, None).gpu, vec![None, Some(offsets), None, None, None]);
    save_to(&db, Some(1), &settings, Gpu::Set(None)).expect("cleared");
    assert_eq!(slots_in(&db, None).gpu[1], None);
    discard(&db);
}

#[test]
fn only_a_slot_with_a_save_is_marked_saved() {
    let db = scratch_db("saved-flags");
    save_to(&db, Some(1), &CustomSettings::official_default(&tables()), Gpu::Keep).expect("save");
    assert_eq!(slots_in(&db, None).saved, [false, true, false, false, false]);
    discard(&db);
}
