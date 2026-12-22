//! The one way the GUI and command-line tool change the EC.

use std::fs::{self, File};
use std::path::PathBuf;
use std::time::Instant;

use app_config::ec_map::APP_PRESENT;
use store::Db;

use crate::remembered::announce_custom;
use crate::remembered::{boost_was_set, fan_floor_was_set, remember};
use crate::state::read_mode_state;
use crate::{
    ActiveMode, Command, EcError, FactoryTables, Mailbox, ModeState, apply, build,
    factory, floor_move,
};

/// The files that go with the EC.
#[derive(Debug, Clone)]
pub struct Paths {
    /// Keeps the factory fan tables, shared with `tools/ec-try`.
    pub database: Db,
    /// Held while writing, so two programs cannot mix their sequences.
    pub lock: PathBuf,
    /// Exists while fan boost was last switched on. Cleared at logout.
    pub boost_flag: PathBuf,
    /// The fan slider's floor, while one is written. Cleared at logout.
    pub fan_floor: PathBuf,
    /// Exists while the user's own custom mode is on. Cleared at logout.
    pub custom_flag: PathBuf,
    /// Exists while the session service runs the mode button. Cleared at logout.
    pub button_owned: PathBuf,
}

impl Paths {
    pub fn standard() -> Result<Self, EcError> {
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .ok_or_else(|| EcError::Refused("HOME is not set".into()))?;
        let state = home.join(".local/state/control-center");
        let runtime = std::env::var_os("XDG_RUNTIME_DIR").map_or_else(|| state.clone(), PathBuf::from);
        let fan_floor = runtime.join("control-center-fan-floor");
        Ok(Self {
            database: Db::standard(),
            lock: state.join("ec.lock"),
            boost_flag: runtime.join("control-center-boost"),
            fan_floor,
            custom_flag: runtime.join("control-center-custom"),
            button_owned: runtime.join("control-center-button-owned"),
        })
    }
}

/// The saved factory tables, or ask the EC for them and save them.
pub fn factory_tables(mailbox: &mut dyn Mailbox, paths: &Paths) -> Result<FactoryTables, EcError> {
    if let Some(tables) = factory::load(&paths.database)? {
        return Ok(tables);
    }
    let tables = factory::read_all(mailbox)?;
    factory::save(&tables, &paths.database)?;
    Ok(tables)
}

/// Carry out one command. `progress` is told (writes done, writes in total).
pub fn run(
    mailbox: &mut dyn Mailbox,
    command: &Command,
    paths: &Paths,
    progress: &mut dyn FnMut(usize, usize),
) -> Result<(), EcError> {
    if let Some(folder) = paths.lock.parent() {
        fs::create_dir_all(folder)?;
    }
    let lock = File::create(&paths.lock)?;
    // Released when `lock` goes out of scope.
    lock.try_lock().map_err(|_| EcError::Busy)?;

    let tables = if command.needs_factory_tables() {
        Some(factory_tables(mailbox, paths)?)
    } else {
        None
    };
    let mut steps = match floor_move::steps(mailbox, command, paths, tables.as_ref())? {
        Some(steps) => steps,
        None => build(command, tables.as_ref())?,
    };
    // Choosing a ready mode normally hands the button back to the controller.
    if paths.button_owned.exists() {
        steps.retain(|step| !(step.address == APP_PRESENT && step.value == 0));
    }
    log::info!("writing {} EC values for {command:?}", steps.len());
    let started = Instant::now();
    // The limits change during the write; whoever watches them must already know.
    announce_custom(command, paths);
    apply(mailbox, &steps, progress)?;
    log::info!("written in {} ms", started.elapsed().as_millis());
    remember(command, paths);
    Ok(())
}

/// What the EC holds now. Boost counts as on until it is switched off here,
/// even if the EC has dropped its own bit, so "off" stays on offer.
pub fn mode_state(mailbox: &mut dyn Mailbox, paths: &Paths) -> Result<ModeState, EcError> {
    let mut state = read_mode_state(mailbox)?;
    if state.boost != boost_was_set(paths) {
        log::info!("fan boost: the EC's bit says {}, last asked {}", state.boost, !state.boost);
    }
    state.boost = state.boost || boost_was_set(paths);
    // Only while the EC still says custom: a restart or another tool ends a floor.
    if state.mode == Some(ActiveMode::Custom)
        && let Some((base, percent)) = fan_floor_was_set(paths)
    {
        state.mode = Some(base);
        state.minimum_fan_percent = percent;
    }
    Ok(state)
}
