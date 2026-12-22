//! Your saved custom-mode setups: named slots, like the vendor app's list.
//! Every save is added to its slot; the newest one is used.

use std::io;

use app_config::limits::{
    CUSTOM_SLOTS, DEFAULT_TEMPERATURE_LIMIT, EDITABLE_CURVE_STEPS, LONGEST_SLOT_NAME,
};
use ec_hal::{CustomSettings, FactoryTables, FanSide};
use gpu_hal::lact::ClockOffsets;
use serde::{Deserialize, Serialize};
use store::Db;

/// Only what a person chooses. Temperatures come from the factory table.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Saved {
    pl1_watts: u8,
    pl2_watts: u8,
    pl4_watts: u8,
    separate_fans: bool,
    cpu_duty: Vec<u8>,
    gpu_duty: Vec<u8>,
    // Saves made before this existed were written with the vendor's 95 degrees.
    #[serde(default = "default_temperature_limit")]
    temperature_limit: Option<u8>,
    #[serde(default)]
    fan_switch_milliseconds: Option<u16>,
    /// GPU offsets to set with this profile; `None` leaves the GPU alone.
    #[serde(default)]
    gpu: Option<ClockOffsets>,
}

fn default_temperature_limit() -> Option<u8> {
    Some(DEFAULT_TEMPERATURE_LIMIT)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Slot {
    name: String,
    versions: Vec<Saved>,
}

#[derive(Debug, Serialize, Deserialize)]
struct Store {
    selected: usize,
    slots: Vec<Slot>,
}

/// The file before slots existed: one list of versions.
#[derive(Deserialize)]
struct OneSetup {
    versions: Vec<Saved>,
}

/// The saved profiles as the window shows them.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CustomSlots {
    pub names: Vec<String>,
    /// The profile applied last; the fan slider keeps using it.
    pub selected: usize,
    /// One setup per name; empty until the factory tables have been read.
    pub setups: Vec<CustomSettings>,
    /// One per name: the GPU offsets that go with it.
    pub gpu: Vec<Option<ClockOffsets>>,
    /// One per name: whether anything was ever saved in it.
    pub saved: Vec<bool>,
}

/// What a save does with the slot's GPU offsets.
#[derive(Clone, Copy)]
enum Gpu {
    Keep,
    Set(Option<ClockOffsets>),
}

/// Its name in the database.
const NAME: &str = "custom_mode";

/// Save into the selected slot.
pub(crate) fn save(settings: &CustomSettings) -> io::Result<()> {
    save_to(&Db::standard(), None, settings, Gpu::Keep)
}

/// Save into `slot` and make it the selected one.
pub(crate) fn save_in(
    slot: usize,
    settings: &CustomSettings,
    gpu: Option<ClockOffsets>,
) -> io::Result<()> {
    save_to(&Db::standard(), Some(slot), settings, Gpu::Set(gpu))
}

/// The GPU offsets of the profile applied last.
pub(crate) fn selected_gpu() -> Option<ClockOffsets> {
    let store = read_or_empty(&Db::standard());
    gpu_of(&store.slots[store.selected])
}

fn gpu_of(slot: &Slot) -> Option<ClockOffsets> {
    slot.versions.last().and_then(|saved| saved.gpu)
}

/// The selected slot's newest setup, or the vendor's default when it has none.
pub(crate) fn load(tables: &FactoryTables) -> CustomSettings {
    load_from(&Db::standard(), tables)
}

pub(crate) fn slots(tables: Option<&FactoryTables>) -> CustomSlots {
    slots_in(&Db::standard(), tables)
}

pub(crate) fn rename(slot: usize, name: &str) -> io::Result<()> {
    rename_in(&Db::standard(), slot, name)
}

fn empty_store() -> Store {
    let slot = |number| Slot { name: format!("Profile {number}"), versions: Vec::new() };
    Store { selected: 0, slots: (1..=CUSTOM_SLOTS).map(slot).collect() }
}

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.to_string())
}

/// A save made before slots existed is read into the first one.
fn read_store(db: &Db) -> io::Result<Store> {
    let Some(text) = db.read(NAME)? else {
        return Ok(empty_store());
    };
    if let Ok(old) = serde_json::from_str::<OneSetup>(&text) {
        let mut store = empty_store();
        store.slots[0].versions = old.versions;
        return Ok(store);
    }
    let store: Store = serde_json::from_str(&text).map_err(io::Error::from)?;
    if store.selected >= store.slots.len() {
        return Err(invalid("the selected slot does not exist"));
    }
    Ok(store)
}

fn write_store(db: &Db, store: &Store) -> io::Result<()> {
    db.write(NAME, &serde_json::to_string_pretty(store)?)
}

fn save_to(
    db: &Db,
    slot: Option<usize>,
    settings: &CustomSettings,
    gpu: Gpu,
) -> io::Result<()> {
    let duties = |side| {
        (0..EDITABLE_CURVE_STEPS).map(|step| settings.table.duty_percent(side, step)).collect()
    };
    let saved = Saved {
        pl1_watts: settings.pl1_watts,
        pl2_watts: settings.pl2_watts,
        pl4_watts: settings.pl4_watts,
        separate_fans: settings.separate_fans,
        cpu_duty: duties(FanSide::Cpu),
        gpu_duty: duties(FanSide::Gpu),
        temperature_limit: settings.temperature_limit,
        fan_switch_milliseconds: settings.fan_switch_milliseconds,
        gpu: None,
    };
    // A damaged save is an error here, so it is never overwritten.
    let mut store = read_store(db)?;
    let selected = slot.unwrap_or(store.selected);
    let Some(chosen) = store.slots.get_mut(selected) else { return Err(invalid("no such profile")) };
    let kept = match gpu {
        Gpu::Keep => gpu_of(chosen),
        Gpu::Set(offsets) => offsets,
    };
    let saved = Saved { gpu: kept, ..saved };
    let versions = &mut chosen.versions;
    if versions.last() != Some(&saved) {
        versions.push(saved);
    }
    store.selected = selected;
    write_store(db, &store)
}

/// The store for showing and loading: a damaged file reads as empty.
fn read_or_empty(db: &Db) -> Store {
    match read_store(db) {
        Ok(store) => store,
        Err(error) => {
            log::warn!("cannot read the custom profiles: {error}");
            empty_store()
        }
    }
}

fn slots_in(db: &Db, tables: Option<&FactoryTables>) -> CustomSlots {
    let store = read_or_empty(db);
    let setups = match tables {
        Some(tables) => store.slots.iter().map(|slot| setup_of(slot, tables)).collect(),
        None => Vec::new(),
    };
    CustomSlots {
        names: store.slots.iter().map(|slot| slot.name.clone()).collect(),
        selected: store.selected,
        setups,
        gpu: store.slots.iter().map(gpu_of).collect(),
        saved: store.slots.iter().map(|slot| !slot.versions.is_empty()).collect(),
    }
}

fn rename_in(db: &Db, slot: usize, name: &str) -> io::Result<()> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > LONGEST_SLOT_NAME {
        return Err(invalid("a name needs 1 to 30 characters"));
    }
    let mut store = read_store(db)?;
    let Some(chosen) = store.slots.get_mut(slot) else { return Err(invalid("no such profile")) };
    chosen.name = name.to_string();
    write_store(db, &store)
}

fn load_from(db: &Db, tables: &FactoryTables) -> CustomSettings {
    let store = read_or_empty(db);
    setup_of(&store.slots[store.selected], tables)
}

/// The slot's newest save on top of the vendor's default.
fn setup_of(slot: &Slot, tables: &FactoryTables) -> CustomSettings {
    let mut settings = CustomSettings::official_default(tables);
    let Some(saved) = slot.versions.last() else { return settings };
    settings.pl1_watts = saved.pl1_watts;
    settings.pl2_watts = saved.pl2_watts;
    settings.pl4_watts = saved.pl4_watts;
    settings.separate_fans = saved.separate_fans;
    settings.temperature_limit = saved.temperature_limit;
    settings.fan_switch_milliseconds = saved.fan_switch_milliseconds;
    for (side, duties) in [(FanSide::Cpu, &saved.cpu_duty), (FanSide::Gpu, &saved.gpu_duty)] {
        for (step, &percent) in duties.iter().take(EDITABLE_CURVE_STEPS).enumerate() {
            if let Err(error) = settings.table.set_duty_percent(side, step, percent) {
                log::warn!("ignoring a saved fan step: {error}");
            }
        }
    }
    settings
}

#[cfg(test)]
#[path = "custom_store_tests.rs"]
mod tests;
