//! All saved user data, in one SQLite file. Each thing has a name; a save that
//! changes it adds a version and the older ones stay.

mod import;
mod schema;

use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, OptionalExtension, params};

/// Where the database lives, below the home folder.
const DATABASE: &str = "Github/control centre/data/control-center.db";
/// Another path, for tests.
const DATABASE_VARIABLE: &str = "CONTROL_CENTER_DB";
/// How long to wait for another program's write to finish.
const BUSY_WAIT: Duration = Duration::from_secs(3);

/// The database file. Cheap to copy around; each call opens it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Db {
    path: PathBuf,
    /// Where files from before the database are imported from when it is new.
    old_home: Option<PathBuf>,
}

impl Db {
    /// A database at this path, with nothing imported.
    pub fn at(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into(), old_home: None }
    }

    /// A database at this path that starts with the files found under `home`.
    pub fn importing(path: impl Into<PathBuf>, home: impl Into<PathBuf>) -> Self {
        Self { path: path.into(), old_home: Some(home.into()) }
    }

    /// The one in the project folder, or the one the test variable names.
    pub fn standard() -> Self {
        if let Some(path) = std::env::var_os(DATABASE_VARIABLE) {
            return Self::at(path);
        }
        // Without HOME this is a relative path, and opening it says so.
        let home = std::env::var_os("HOME").map_or_else(PathBuf::new, PathBuf::from);
        Self::importing(home.join(DATABASE), home)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn open(&self) -> io::Result<Connection> {
        if let Some(folder) = self.path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let connection = Connection::open(&self.path).map_err(failed)?;
        connection.busy_timeout(BUSY_WAIT).map_err(failed)?;
        schema::bring_up_to_date(&connection, &self.path, self.old_home.as_deref())?;
        Ok(connection)
    }

    /// The newest version of `name`; `None` if never saved or removed since.
    pub fn read(&self, name: &str) -> io::Result<Option<String>> {
        Ok(newest(&self.open()?, name)?.and_then(|(body, _)| body))
    }

    /// When the newest version was saved.
    pub fn saved_at(&self, name: &str) -> io::Result<Option<SystemTime>> {
        let found = newest(&self.open()?, name)?;
        Ok(found.map(|(_, seconds)| UNIX_EPOCH + Duration::from_secs(seconds.max(0) as u64)))
    }

    /// Save a new version, unless nothing changed.
    pub fn write(&self, name: &str, body: &str) -> io::Result<()> {
        self.add(name, Some(body))
    }

    /// Save a new version even when nothing changed, so its date is now.
    pub fn write_dated(&self, name: &str, body: &str) -> io::Result<()> {
        insert(&self.open()?, name, Some(body), SystemTime::now())
    }

    /// Mark `name` as gone. Its versions stay.
    pub fn remove(&self, name: &str) -> io::Result<()> {
        self.add(name, None)
    }

    fn add(&self, name: &str, body: Option<&str>) -> io::Result<()> {
        let connection = self.open()?;
        let current = newest(&connection, name)?.and_then(|(body, _)| body);
        if current.as_deref() == body {
            return Ok(());
        }
        insert(&connection, name, body, SystemTime::now())
    }

    /// Every name starting with `prefix` that is not removed, sorted.
    pub fn names(&self, prefix: &str) -> io::Result<Vec<String>> {
        let connection = self.open()?;
        let mut statement = connection
            .prepare(
                "SELECT name FROM document AS d WHERE body IS NOT NULL AND substr(name, 1, ?2) = ?1 \
                 AND version = (SELECT max(version) FROM document WHERE name = d.name) ORDER BY name",
            )
            .map_err(failed)?;
        let length = prefix.chars().count() as i64;
        let rows = statement.query_map(params![prefix, length], |row| row.get(0)).map_err(failed)?;
        rows.collect::<Result<Vec<String>, _>>().map_err(failed)
    }
}

fn failed(error: rusqlite::Error) -> io::Error {
    io::Error::other(format!("database: {error}"))
}

/// (body, saved at) of the newest version.
fn newest(connection: &Connection, name: &str) -> io::Result<Option<(Option<String>, i64)>> {
    connection
        .query_row(
            "SELECT body, saved_at FROM document WHERE name = ?1 ORDER BY version DESC LIMIT 1",
            [name],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()
        .map_err(failed)
}

fn insert(connection: &Connection, name: &str, body: Option<&str>, at: SystemTime) -> io::Result<()> {
    let seconds = at.duration_since(UNIX_EPOCH).map_or(0, |since| since.as_secs() as i64);
    connection
        .execute(
            "INSERT INTO document (name, version, body, saved_at) \
             SELECT ?1, coalesce(max(version), 0) + 1, ?2, ?3 FROM document WHERE name = ?1",
            params![name, body, seconds],
        )
        .map_err(failed)?;
    Ok(())
}

#[cfg(test)]
mod tests;
