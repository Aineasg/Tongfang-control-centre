//! Applying the user's saved custom profiles, for the EC thread.

use app_core::{ClockOffsets, EcDesk};
use ec_hal::{Command, CustomSettings, EcError};

use crate::service::board::Board;
use crate::service::ec_worker::{after_write, show_progress};
use crate::service::mode_change::{ModeChange, slot_in_force};

pub(crate) fn apply_custom(
    slot: usize,
    settings: CustomSettings,
    gpu: Option<ClockOffsets>,
    desk: &mut EcDesk,
    board: &Board,
    change: &mut ModeChange,
) -> Result<(), String> {
    let title = "Custom mode".to_string();
    change.starts(slot_in_force(desk, slot));
    let result = desk.apply_custom(slot, &settings, gpu, &mut |done, total| {
        show_progress(board, &title, done, total);
    });
    match &result {
        Ok(()) => change.worked(&Command::Custom(Box::new(settings))),
        Err(_) => change.failed(),
    }
    after_write(title, result, true, desk, board)
}

/// Read now: the mode button and commands also change which profile is selected.
pub(crate) fn apply_selected(desk: &mut EcDesk, board: &Board, change: &mut ModeChange) -> Result<(), String> {
    // Asks the EC for its tables if they were never saved.
    if let Err(error) = desk.factory_tables() {
        board.say(format!("Custom mode: {error}"), true);
        return Err(error.to_string());
    }
    let slots = desk.custom_slots();
    let Some(settings) = slots.setups.get(slots.selected) else {
        return Err("that profile does not exist".to_string());
    };
    let gpu = slots.gpu.get(slots.selected).copied().flatten();
    apply_custom(slots.selected, settings.clone(), gpu, desk, board, change)
}

/// A saved profile as it is; an empty one is refused.
pub(crate) fn apply_slot(
    slot: usize,
    desk: &mut EcDesk,
    board: &Board,
    change: &mut ModeChange,
) -> Result<(), String> {
    let result = apply_saved(slot, desk, change);
    let worked = result.is_ok();
    after_write("Custom mode".to_string(), result, worked, desk, board)
}

/// Also what the mode button does after Turbo.
pub(crate) fn apply_saved(slot: usize, desk: &mut EcDesk, change: &mut ModeChange) -> Result<(), EcError> {
    // Refused before it is announced: nothing changes, so there is nothing to undo.
    if desk.custom_slots().saved.get(slot) != Some(&true) {
        return Err(EcError::Refused("nothing is saved in that profile".to_string()));
    }
    change.starts(slot_in_force(desk, slot));
    match desk.apply_saved_slot(slot) {
        Ok(command) => {
            change.worked(&command);
            Ok(())
        }
        Err(error) => {
            change.failed();
            Err(error)
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use super::*;

    #[test]
    fn a_profile_that_does_not_exist_is_refused_without_a_word() {
        let (news, heard) = mpsc::channel();
        let (gpu, asked) = mpsc::channel();
        let mut change = ModeChange::new(news, gpu);
        // Refused before anything reaches the EC.
        assert!(apply_saved(usize::MAX, &mut EcDesk::new(), &mut change).is_err());
        assert!(heard.try_recv().is_err());
        assert!(asked.try_recv().is_err());
    }
}
