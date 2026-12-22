//! Passes the hotkeys on: the mode button to the EC thread, the keyboard light
//! keys to the hardware thread.

use std::sync::mpsc::{RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use app_config::limits::BUTTON_RECLAIM_SECONDS;
use ec_hal::Hotkey;

use crate::messages::{Cmd, EcRequest};
use crate::service::Job;
use crate::service::board::Board;

/// True when the service takes over the mode button.
pub(crate) fn spawn(board: Board, ec: Sender<Job<EcRequest>>, commands: Sender<Job<Cmd>>) -> bool {
    // Without it the key cannot be asked for, nor the button taken over.
    if let Err(refused) = ec_hal::model::check_this_machine() {
        log::warn!("hotkeys: {refused}");
        return false;
    }
    if !ec_hal::acpi::acpi_available() {
        log::warn!("acpi_call is not loaded: the mode button and keyboard light keys are not handled");
        return false;
    }
    let keys = match ec_hal::watch_hotkeys() {
        Ok(keys) => keys,
        // Without the events the button must stay with the controller.
        Err(error) => {
            log::error!("the mode button and keyboard light keys will not work: {error}");
            return false;
        }
    };
    // Counted like a window's requests: the EC thread takes one off for each.
    let to_ec = move |request| {
        board.lock().queued += 1;
        ec.send(Job::unanswered(request)).is_ok()
    };
    to_ec(EcRequest::ClaimModeButton);
    std::thread::spawn(move || {
        let every = Duration::from_secs(BUTTON_RECLAIM_SECONDS);
        let mut claimed_at = Instant::now();
        loop {
            let sent = match keys.recv_timeout(every) {
                Ok(Hotkey::ModeButton) => to_ec(EcRequest::ModeButton),
                Ok(key) => commands.send(Job::unanswered(Cmd::KeyboardLightKey(key == Hotkey::LightUp))).is_ok(),
                Err(RecvTimeoutError::Timeout) => true,
                Err(RecvTimeoutError::Disconnected) => return,
            };
            if !sent {
                return;
            }
            if claimed_at.elapsed() >= every {
                claimed_at = Instant::now();
                if !to_ec(EcRequest::ClaimModeButton) {
                    return;
                }
            }
        }
    });
    true
}
