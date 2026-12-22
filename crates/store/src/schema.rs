//! The table layout. Changes are forward steps only, each after a snapshot.

use std::io;
use std::path::Path;

use rusqlite::{Connection, TransactionBehavior};

use crate::{failed, import};

/// One entry per layout change; never edit an entry that has shipped.
const STEPS: [&str; 1] = ["CREATE TABLE document (
    name TEXT NOT NULL,
    version INTEGER NOT NULL,
    body TEXT,
    saved_at INTEGER NOT NULL,
    PRIMARY KEY (name, version)
)"];

fn version_of(connection: &Connection) -> io::Result<usize> {
    let version: i64 =
        connection.query_row("PRAGMA user_version", [], |row| row.get(0)).map_err(failed)?;
    Ok(version.max(0) as usize)
}

pub(crate) fn bring_up_to_date(
    connection: &Connection,
    path: &Path,
    old_home: Option<&Path>,
) -> io::Result<()> {
    let found = version_of(connection)?;
    if found == STEPS.len() {
        return Ok(());
    }
    if found > STEPS.len() {
        return Err(io::Error::other("the database was written by a newer version of this program"));
    }
    if found > 0 {
        let snapshot = path.with_extension(format!("v{found}.db"));
        connection
            .execute("VACUUM INTO ?1", [snapshot.to_string_lossy().as_ref()])
            .map_err(failed)?;
    }
    // "Immediate" takes the write lock first, so two programs cannot both do this.
    let step = rusqlite::Transaction::new_unchecked(connection, TransactionBehavior::Immediate)
        .map_err(failed)?;
    let found = version_of(&step)?;
    for sql in &STEPS[found..] {
        step.execute_batch(sql).map_err(failed)?;
    }
    if found == 0
        && let Some(home) = old_home
    {
        import::old_files(&step, home)?;
    }
    step.pragma_update(None, "user_version", STEPS.len() as i64).map_err(failed)?;
    step.commit().map_err(failed)
}
