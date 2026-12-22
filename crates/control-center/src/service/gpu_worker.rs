//! The GPU thread. LACT needs seconds to confirm new clock offsets, so they are
//! set here and never keep the next mode change waiting.

use std::sync::mpsc::{self, Sender};
use std::thread::JoinHandle;

use app_core::gpu_overclock;
use ec_hal::Command;

use crate::popup::Popup;
use crate::service::board::Board;

pub(crate) enum GpuRequest {
    /// This mode was written; set the offsets that go with it.
    Follow(Command),
    TurboOverclock { on: bool, turbo_active: bool },
    /// Only read what is set now.
    Refresh,
    Stop,
}

/// The thread ends on `GpuRequest::Stop`, after finishing what was asked before
/// it: offsets that are written but not confirmed would be taken back.
pub(crate) fn spawn(board: Board) -> std::io::Result<(Sender<GpuRequest>, JoinHandle<()>)> {
    let (sender, receiver) = mpsc::channel::<GpuRequest>();
    let thread = std::thread::Builder::new().name("gpu".into()).spawn(move || {
        let mut popup = Popup::default();
        while let Ok(first) = receiver.recv() {
            let mut waiting = vec![first];
            waiting.extend(receiver.try_iter());
            for request in newest_mode_only(waiting) {
                if matches!(request, GpuRequest::Stop) {
                    return;
                }
                if let Err(error) = carry_out(request) {
                    board.say(format!("GPU offsets: {error}"), true);
                    popup.show("GPU offsets not set", &error);
                }
                publish(&board);
            }
        }
    })?;
    Ok((sender, thread))
}

fn carry_out(request: GpuRequest) -> Result<(), String> {
    match request {
        GpuRequest::Follow(command) => gpu_overclock::after_ec_command(&command),
        GpuRequest::TurboOverclock { on, turbo_active } => gpu_overclock::set_turbo_oc(on, turbo_active),
        // Stop is handled by the loop that calls this.
        GpuRequest::Refresh | GpuRequest::Stop => Ok(()),
    }
}

/// Modes passed through quickly need no offsets of their own.
fn newest_mode_only(waiting: Vec<GpuRequest>) -> Vec<GpuRequest> {
    let is_mode = |request: &GpuRequest| matches!(request, GpuRequest::Follow(_));
    let newest = waiting.iter().rposition(is_mode);
    let numbered = waiting.into_iter().enumerate();
    let kept = numbered.filter(|(index, request)| !is_mode(request) || Some(*index) == newest);
    kept.map(|(_, request)| request).collect()
}

/// Asks LACT before locking, so the window never waits on it.
fn publish(board: &Board) {
    let offsets = gpu_overclock::current_offsets();
    let turbo_oc = gpu_overclock::turbo_oc();
    let mut telemetry = board.lock();
    telemetry.gpu_offsets = offsets;
    telemetry.turbo_oc = turbo_oc;
    drop(telemetry);
    board.redraw();
}

#[cfg(test)]
mod tests {
    use super::*;
    use ec_hal::ReadyMode;

    #[test]
    fn only_the_newest_mode_sets_offsets_and_nothing_else_is_dropped() {
        let follow = |mode| GpuRequest::Follow(Command::Mode(mode));
        let waiting = vec![
            follow(ReadyMode::Turbo),
            GpuRequest::TurboOverclock { on: true, turbo_active: false },
            follow(ReadyMode::Office),
            GpuRequest::Stop,
        ];
        let kept = newest_mode_only(waiting);
        assert_eq!(kept.len(), 3);
        assert!(matches!(kept[0], GpuRequest::TurboOverclock { on: true, .. }));
        assert!(matches!(kept[1], GpuRequest::Follow(Command::Mode(ReadyMode::Office))));
        assert!(matches!(kept[2], GpuRequest::Stop));
    }
}
