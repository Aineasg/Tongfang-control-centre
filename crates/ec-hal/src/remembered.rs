//! What was last asked for, where the EC cannot be asked cheaply or at all.
//! Small files in the runtime folder, gone at logout. Only the displays and the
//! slider's short write read them, so a failure is logged, not returned.

use std::fs;
use std::path::Path;

use crate::{ActiveMode, Command, Paths, ReadyMode};

/// Record what a command that was just written has changed.
pub(crate) fn remember(command: &Command, paths: &Paths) {
    match command {
        Command::Boost(on) => keep(&paths.boost_flag, on.then(String::new)),
        // Writing a mode ends boost and replaces the fan curve.
        Command::Mode(_) => record(paths, None, false),
        Command::Custom(settings) => {
            record(paths, None, true);
            if settings.wants_fan_boost() {
                keep(&paths.boost_flag, Some(String::new()));
            }
        }
        Command::FanFloor { mode, percent } => {
            record(paths, Some((ActiveMode::Ready(*mode), *percent)), false);
        }
        Command::CustomFloor { percent, .. } => {
            record(paths, Some((ActiveMode::Custom, *percent)), true);
        }
        Command::Battery(_) => {}
    }
}

/// Marks custom mode before its write starts, not only after it.
pub(crate) fn announce_custom(command: &Command, paths: &Paths) {
    if matches!(command, Command::Custom(_)) {
        keep(&paths.custom_flag, Some(String::new()));
    }
}

fn record(paths: &Paths, floor: Option<(ActiveMode, u8)>, custom: bool) {
    keep(&paths.boost_flag, None);
    let floor = floor.map(|(base, percent)| format!("{} {percent}", base_name(base)));
    keep(&paths.fan_floor, floor);
    keep(&paths.custom_flag, custom.then(String::new));
}

/// Writes the file, or removes it for `None`.
fn keep(path: &Path, content: Option<String>) {
    let result = match content {
        Some(text) => fs::write(path, text),
        None if path.exists() => fs::remove_file(path),
        None => Ok(()),
    };
    if let Err(error) = result {
        log::warn!("could not record the fan setting in {}: {error}", path.display());
    }
}

pub fn boost_was_set(paths: &Paths) -> bool {
    paths.boost_flag.exists()
}

/// Custom mode as the user chose it, not the slider's use of it.
pub fn custom_was_set(paths: &Paths) -> bool {
    paths.custom_flag.exists()
}

/// The slider's floor and the mode it was set in.
pub fn fan_floor_was_set(paths: &Paths) -> Option<(ActiveMode, u8)> {
    let text = fs::read_to_string(&paths.fan_floor).ok()?;
    let (name, percent) = text.trim().split_once(' ')?;
    let ready = ReadyMode::ALL.into_iter().map(ActiveMode::Ready);
    let base = ready.chain([ActiveMode::Custom]).find(|base| base_name(*base) == name)?;
    Some((base, percent.parse().ok()?))
}

fn base_name(base: ActiveMode) -> &'static str {
    match base {
        ActiveMode::Ready(mode) => mode.name(),
        ActiveMode::Custom => "Custom",
    }
}
