//! The EC thread. Every EC call the window makes goes through here, one at a
//! time, so sequences and reads never overlap.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::{self, Sender};
use std::thread::JoinHandle;

use app_core::EcDesk;
use ec_hal::{ActiveMode, Command, EcError, ReadyMode, fan_speed_command};

use crate::messages::{EcRequest, Writing};
use crate::service::board::Board;
use crate::service::custom_profile::{apply_custom, apply_selected, apply_slot};
use crate::service::ec_queue::latest_only;
use crate::service::gpu_worker::GpuRequest;
use crate::service::mode_change::{ModeChange, ready_in_force, slot_in_force};
use crate::service::{Job, mode_button};

/// The thread ends on `EcRequest::Stop`, after finishing what was asked before it.
pub(crate) fn spawn(
    board: Board,
    mut change: ModeChange,
) -> std::io::Result<(Sender<Job<EcRequest>>, JoinHandle<()>)> {
    let (sender, receiver) = mpsc::channel::<Job<EcRequest>>();
    let thread = std::thread::Builder::new().name("ec".into()).spawn(move || {
        let mut desk = EcDesk::new();
        publish_saved(&desk, &board);
        change.ask_gpu(GpuRequest::Refresh);
        while let Ok(first) = receiver.recv() {
            // Everything that piled up during the last write.
            let mut waiting = vec![first];
            waiting.extend(receiver.try_iter());
            let asked = waiting.len();
            let waiting = latest_only(waiting);
            finished(&board, asked - waiting.len());
            for job in waiting {
                if matches!(job.request, EcRequest::Stop) {
                    return;
                }
                let result = handle_safely(job.request, &mut desk, &board, &mut change);
                finished(&board, 1);
                if let Some(answer) = job.answer
                    && answer.send(result).is_err()
                {
                    log::debug!("nothing was waiting for the answer");
                }
            }
        }
    })?;
    Ok((sender, thread))
}

fn handle_safely(
    request: EcRequest,
    desk: &mut EcDesk,
    board: &Board,
    change: &mut ModeChange,
) -> Result<(), String> {
    let handled = catch_unwind(AssertUnwindSafe(|| handle(request, desk, board, change)));
    board.lock().written = change.written();
    handled.unwrap_or_else(|_| {
        let text = "That EC action failed with an internal error; see the log.";
        board.lock().writing = None;
        board.say(text, true);
        Err(text.to_string())
    })
}

/// The window shows what was asked for until nothing is left to do.
fn finished(board: &Board, count: usize) {
    let mut telemetry = board.lock();
    telemetry.queued = telemetry.queued.saturating_sub(count);
    drop(telemetry);
    board.redraw();
}

fn turbo_overclock(on: bool, desk: &mut EcDesk, board: &Board, change: &ModeChange) {
    let active = change.just_written().or_else(|| {
        desk.mode_state().ok().and_then(|state| state.active(ec_hal::read_limits()))
    });
    let turbo_active = active == Some(ActiveMode::Ready(ReadyMode::Turbo));
    // Shown as asked for; the GPU thread publishes what came of it.
    board.lock().turbo_oc = on;
    change.ask_gpu(GpuRequest::TurboOverclock { on, turbo_active });
}

/// What is already on disk; this does not touch the EC.
fn publish_saved(desk: &EcDesk, board: &Board) {
    let factory = desk.saved_factory_tables();
    let slots = desk.custom_slots();
    let mut telemetry = board.lock();
    telemetry.custom_slots = slots;
    telemetry.factory = factory;
    telemetry.custom_version += 1;
}

fn handle(
    request: EcRequest,
    desk: &mut EcDesk,
    board: &Board,
    change: &mut ModeChange,
) -> Result<(), String> {
    match request {
        EcRequest::Write(command) => return write(command, desk, board, change),
        EcRequest::FanSpeed(percent) => return fan_speed(percent, desk, board, change),
        EcRequest::ReadFactoryTables => read_factory_tables(desk, board),
        EcRequest::ApplyCustom { slot, settings, gpu } => {
            return apply_custom(slot, *settings, gpu, desk, board, change);
        }
        EcRequest::TurboOverclock(on) => turbo_overclock(on, desk, board, change),
        EcRequest::RenameCustomSlot { slot, name } => rename_slot(slot, &name, desk, board),
        EcRequest::ReadModeState => read_mode(desk, board),
        EcRequest::ApplySelected => return apply_selected(desk, board, change),
        EcRequest::ApplySlot(slot) => return apply_slot(slot, desk, board, change),
        EcRequest::ModeButton => return press_mode_button(desk, board, change),
        EcRequest::ClaimModeButton => mode_button::claim(),
        // Handled by the loop that calls this.
        EcRequest::Stop => {}
    }
    Ok(())
}

fn press_mode_button(desk: &mut EcDesk, board: &Board, change: &mut ModeChange) -> Result<(), String> {
    match mode_button::press(desk, change) {
        Ok(true) => {}
        Ok(false) => return Ok(()),
        Err(error) => {
            board.say(format!("Mode button: {error}"), true);
            return Err(error);
        }
    }
    read_mode(desk, board);
    publish_saved(desk, board);
    Ok(())
}

/// Only the names change, so unapplied edits on screen are kept.
fn rename_slot(slot: usize, name: &str, desk: &mut EcDesk, board: &Board) {
    match desk.rename_custom_slot(slot, name) {
        Ok(()) => board.lock().custom_slots = desk.custom_slots(),
        Err(error) => board.say(format!("Custom profiles: {error}"), true),
    }
}

fn read_mode(desk: &mut EcDesk, board: &Board) {
    match desk.mode_state() {
        Ok(mode_state) => {
            let mut telemetry = board.lock();
            telemetry.mode_state = Some(mode_state);
            telemetry.mode_read_failed = false;
        }
        Err(error) => {
            // Said once: the read is retried every second.
            let already_said = std::mem::replace(&mut board.lock().mode_read_failed, true);
            if !already_said {
                board.say(format!("cannot read the mode: {error}"), true);
            }
        }
    }
}

fn fan_speed(percent: u8, desk: &mut EcDesk, board: &Board, change: &mut ModeChange) -> Result<(), String> {
    let custom = desk.saved_custom_settings();
    let command = desk.mode_state().and_then(|state| {
        // The limits still name the old mode just after a change.
        let active = change.just_written().or_else(|| state.active(ec_hal::read_limits()));
        fan_speed_command(percent, active, custom.as_ref())
    });
    match command {
        Ok(command) => write(command, desk, board, change),
        Err(error) => {
            board.lock().writing = None;
            board.say(format!("Fan speed: {error}"), true);
            Err(error.to_string())
        }
    }
}

/// The name shown while a command is being written.
fn title_of(command: &Command) -> String {
    match command {
        Command::Mode(mode) => format!("{} mode", mode.label()),
        Command::Custom(_) => "Custom mode".to_string(),
        Command::Boost(true) => "Fan boost on".to_string(),
        Command::Boost(false) => "Fan boost off".to_string(),
        Command::FanFloor { percent, .. } | Command::CustomFloor { percent, .. } => {
            format!("Fans at least {percent}%")
        }
        Command::Battery(mode) => format!("Battery protection: {}", mode.name()),
    }
}

fn write(
    command: Command,
    desk: &mut EcDesk,
    board: &Board,
    change: &mut ModeChange,
) -> Result<(), String> {
    let title = title_of(&command);
    let changes_mode = match &command {
        Command::Mode(mode) => Some(ready_in_force(*mode)),
        Command::Custom(_) => Some(slot_in_force(desk, desk.custom_slots().selected)),
        _ => None,
    };
    let is_mode = changes_mode.is_some();
    if let Some(mode) = changes_mode {
        change.starts(mode);
    }
    let result = desk.run_ec(&command, &mut |done, total| show_progress(board, &title, done, total));
    match &result {
        Ok(()) => change.worked(&command),
        Err(_) if is_mode => change.failed(),
        Err(_) => {}
    }
    let rewrote_custom = matches!(command, Command::Custom(_));
    after_write(title, result, rewrote_custom, desk, board)
}

pub(crate) fn show_progress(board: &Board, title: &str, done: usize, total: usize) {
    board.lock().writing = Some(Writing { title: title.to_string(), done, total });
    board.redraw();
}

/// Reads back what the EC now does and tells the user how it went.
pub(crate) fn after_write(
    title: String,
    result: Result<(), EcError>,
    rewrote_custom: bool,
    desk: &mut EcDesk,
    board: &Board,
) -> Result<(), String> {
    read_mode(desk, board);
    let factory = desk.saved_factory_tables();
    {
        let limits = ec_hal::read_limits();
        let mut telemetry = board.lock();
        if let (Some(limits), Some(sensors)) = (limits, telemetry.sensors.as_mut()) {
            sensors.limits = limits;
        }
        telemetry.writing = None;
        telemetry.factory = factory;
    }
    // A failed apply keeps the edits on screen instead of replacing them.
    if rewrote_custom && result.is_ok() {
        publish_saved(desk, board);
    }
    match result {
        Ok(()) => {
            board.say(format!("{title} applied"), false);
            Ok(())
        }
        Err(error) => {
            board.say(format!("{title}: {error}"), true);
            Err(error.to_string())
        }
    }
}

fn read_factory_tables(desk: &mut EcDesk, board: &Board) {
    let result = desk.factory_tables();
    board.lock().writing = None;
    match result {
        Ok(_) => publish_saved(desk, board),
        Err(error) => board.say(format!("Factory fan tables: {error}"), true),
    }
}
