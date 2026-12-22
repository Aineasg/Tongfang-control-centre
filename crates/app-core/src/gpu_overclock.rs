//! Turbo "OC ON" and a custom profile's GPU offsets, set through LACT. What was
//! there before is remembered, so leaving puts it back.

use std::io;

use app_config::gpu::TURBO_CORE_OFFSET;
use ec_hal::{Command, ReadyMode};
use gpu_hal::lact::{self, ClockOffsets};
use serde::{Deserialize, Serialize};
use store::Db;

use crate::custom_store;

/// An override this app made and has not yet undone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
struct Change {
    before: ClockOffsets,
    ours: ClockOffsets,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Record {
    turbo_oc: bool,
    change: Option<Change>,
}

#[derive(Debug, Clone, Copy)]
enum Wanted {
    Turbo,
    Profile(ClockOffsets),
    Nothing,
}

struct Plan {
    write: Option<ClockOffsets>,
    /// What you had before this app changed anything.
    before: ClockOffsets,
    change: Option<Change>,
}

/// What to write, given what this app changed earlier and what LACT has now.
fn plan(change: Option<Change>, current: ClockOffsets, wanted: Wanted) -> Plan {
    // An override that no longer matches was replaced by you: forget it.
    let ours = change.filter(|change| change.ours == current);
    let before = ours.map_or(current, |change| change.before);
    let target = match wanted {
        Wanted::Turbo => ClockOffsets { core_mhz: TURBO_CORE_OFFSET, ..before },
        Wanted::Profile(offsets) => offsets,
        Wanted::Nothing => before,
    };
    Plan {
        write: (target != current).then_some(target),
        before,
        change: (target != before).then_some(Change { before, ours: target }),
    }
}

/// Its name in the database.
const NAME: &str = "gpu_offsets";

fn load(db: &Db) -> io::Result<Record> {
    match db.read(NAME)? {
        Some(text) => serde_json::from_str(&text).map_err(io::Error::from),
        None => Ok(Record::default()),
    }
}

fn store(db: &Db, record: &Record) -> io::Result<()> {
    db.write(NAME, &serde_json::to_string_pretty(record)?)
}

fn describe(error: io::Error) -> String {
    format!("GPU offset record: {error}")
}

/// Bring LACT in line with `wanted`. Talks to LACT only when there is something
/// to set or undo.
fn follow(mut record: Record, wanted: Wanted) -> Result<(), String> {
    let db = Db::standard();
    if matches!(wanted, Wanted::Nothing) && record.change.is_none() {
        return Ok(());
    }
    let plan = plan(record.change, lact::read_offsets()?, wanted);
    record.change = plan.change;
    // An override is recorded before it is written, so a crash can be undone;
    // an undo is recorded only once it has worked, so it can be tried again.
    if record.change.is_some() {
        store(&db, &record).map_err(describe)?;
    }
    if let Some(offsets) = plan.write {
        lact::write_offsets(offsets, plan.before)?;
    }
    store(&db, &record).map_err(describe)
}

/// Call after an EC command was written successfully.
pub fn after_ec_command(command: &Command) -> Result<(), String> {
    match command {
        Command::Mode(mode) => {
            let record = load(&Db::standard()).map_err(describe)?;
            let turbo = *mode == ReadyMode::Turbo && record.turbo_oc;
            follow(record, if turbo { Wanted::Turbo } else { Wanted::Nothing })
        }
        Command::Custom(_) => {
            let record = load(&Db::standard()).map_err(describe)?;
            let wanted = custom_store::selected_gpu().map_or(Wanted::Nothing, Wanted::Profile);
            follow(record, wanted)
        }
        // Fan and battery changes leave the GPU as it is.
        _ => Ok(()),
    }
}

/// What LACT has now; `None` when the service does not answer.
pub fn current_offsets() -> Option<ClockOffsets> {
    lact::read_offsets().ok()
}

pub fn turbo_oc() -> bool {
    load(&Db::standard()).is_ok_and(|record| record.turbo_oc)
}

/// Remember the choice; when Turbo is on now, act on it straight away.
pub fn set_turbo_oc(on: bool, turbo_active: bool) -> Result<(), String> {
    let db = Db::standard();
    let mut record = load(&db).map_err(describe)?;
    record.turbo_oc = on;
    store(&db, &record).map_err(describe)?;
    if !turbo_active {
        return Ok(());
    }
    follow(record, if on { Wanted::Turbo } else { Wanted::Nothing })
}

#[cfg(test)]
#[path = "gpu_overclock_tests.rs"]
mod tests;
