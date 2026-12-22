//! The hardware thread: lighting, battery saver, animation frames and polling.
//! EC changes are on their own thread (`ec_worker`).

use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use app_core::AppState;

use crate::messages::{Cmd, EcRequest};
use crate::service::board::Board;
use crate::service::command_queue;
use crate::service::draw_watch::DrawWatch;
use crate::popup::Popup;
use crate::service::worker_commands::{handle, publish_keyboard};
use crate::service::Job;

const STATUS_EVERY: Duration = Duration::from_secs(1);
const DEVICES_EVERY: Duration = Duration::from_secs(5);

/// The thread ends on `Cmd::Stop`, after finishing what was asked before it.
/// Returns once the hardware handles exist, so that nothing has taken cores
/// offline before the battery saver has listed them.
pub(crate) fn spawn(
    board: Board,
    ec: Sender<Job<EcRequest>>,
) -> std::io::Result<(Sender<Job<Cmd>>, JoinHandle<()>)> {
    let (commands, receiver) = mpsc::channel::<Job<Cmd>>();
    let (ready, built) = mpsc::channel::<()>();
    let thread = std::thread::Builder::new().name("hardware".into()).spawn(move || {
        // Built here, so the hardware handles never cross threads.
        let mut state = AppState::new();
        if ready.send(()).is_err() {
            log::warn!("nothing waited for the hardware thread to start");
        }
        publish_start(&mut state, &board);
        run(&mut state, &board, &receiver, &ec);
        state.shutdown();
    })?;
    if built.recv().is_err() {
        log::error!("the hardware thread ended while starting");
    }
    Ok((commands, thread))
}

fn publish_start(state: &mut AppState, board: &Board) {
    let profiles = state.list_profiles();
    board.lock().profiles = profiles;
    publish_keyboard(state, board);
    publish_bios(board);
    board.redraw();
}

/// Read at start and after a change, not polled: each read calls the firmware.
pub(crate) fn publish_bios(board: &Board) {
    let settings = app_core::read_bios_settings();
    if let Err(error) = &settings {
        log::warn!("{error}");
    }
    let mut telemetry = board.lock();
    telemetry.bios = settings.ok();
    telemetry.bios_busy = false;
    telemetry.oc_menu_helper = app_core::oc_menu_helper_installed();
}

struct Timers {
    status: Option<Instant>,
    devices: Option<Instant>,
    next_frame: Instant,
    /// The limits when the mode registers were last asked for.
    limits_at_mode_read: Option<(u8, u8)>,
}

/// Sleep until the next thing is due. A command still wakes the thread at once.
fn sleep_time(last_status: Option<Instant>, next_frame: Option<Instant>, now: Instant) -> Duration {
    let until_status = match last_status {
        Some(at) => STATUS_EVERY.saturating_sub(now.saturating_duration_since(at)),
        None => Duration::ZERO,
    };
    match next_frame {
        Some(frame) => until_status.min(frame.saturating_duration_since(now)),
        None => until_status,
    }
}

fn due(last: Option<Instant>, every: Duration) -> bool {
    last.is_none_or(|at| at.elapsed() >= every)
}

fn run(state: &mut AppState, board: &Board, receiver: &mpsc::Receiver<Job<Cmd>>, ec: &Sender<Job<EcRequest>>) {
    let mut timers = Timers { status: None, devices: None, next_frame: Instant::now(), limits_at_mode_read: None };
    let mut watch = DrawWatch::default();
    let mut popup = Popup::default();
    let mut on_screen = true;
    loop {
        let next_frame = state.animation_frame_interval(on_screen).map(|_| timers.next_frame);
        let wait = sleep_time(timers.status, next_frame, Instant::now());
        match receiver.recv_timeout(wait) {
            Ok(job) => {
                if handle_waiting(job, receiver, state, board, &mut popup) {
                    return;
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        draw_frame(state, board, on_screen, &mut timers);
        if due(timers.status, STATUS_EVERY) {
            timers.status = Some(Instant::now());
            // A hidden window draws nothing, and then nothing is read for it.
            on_screen = watch.drew_since_last_look(board.lock().frames_drawn);
            if on_screen {
                poll_status(state, board, &mut timers, ec);
            }
        }
        if on_screen && due(timers.devices, DEVICES_EVERY) {
            timers.devices = Some(Instant::now());
            let devices = (state.redragon_connected(), state.logitech_connected());
            board.lock().devices = devices;
            board.redraw();
        }
    }
}

/// Takes everything already queued, so a long drag is one keyboard write.
/// True when told to stop.
fn handle_waiting(
    first: Job<Cmd>,
    receiver: &mpsc::Receiver<Job<Cmd>>,
    state: &mut AppState,
    board: &Board,
    popup: &mut Popup,
) -> bool {
    let mut waiting = vec![first];
    waiting.extend(receiver.try_iter());
    for job in command_queue::join(waiting) {
        if matches!(job.request, Cmd::Stop) {
            return true;
        }
        let result = handle(job.request, state, board, popup);
        // A command that gave up waiting is no reason to fail.
        if let Some(answer) = job.answer
            && answer.send(result).is_err()
        {
            log::debug!("nothing was waiting for the answer");
        }
    }
    board.redraw();
    false
}

fn draw_frame(state: &mut AppState, board: &Board, on_screen: bool, timers: &mut Timers) {
    let Some(interval) = state.animation_frame_interval(on_screen) else { return };
    let now = Instant::now();
    if now < timers.next_frame {
        return;
    }
    let frame = state.animation_tick();
    if on_screen {
        board.lock().keyboard_frame = frame;
        board.redraw();
    }
    // Counted from the deadline to keep the average rate, but never in a burst.
    timers.next_frame += interval;
    if timers.next_frame < now {
        timers.next_frame = now + interval;
    }
}

fn poll_status(state: &mut AppState, board: &Board, timers: &mut Timers, ec: &Sender<Job<EcRequest>>) {
    let sensors = ec_hal::read_sensors();
    let limits = sensors.as_ref().map(|readings| readings.limits);
    // The mode registers need EC commands, so they are read only when the
    // limits show something changed, such as the mode button.
    let failed = board.lock().mode_read_failed;
    if limits.is_some() && (limits != timers.limits_at_mode_read || failed) {
        timers.limits_at_mode_read = limits;
        board.lock().queued += 1;
        if ec.send(Job::unanswered(EcRequest::ReadModeState)).is_err() {
            board.say("the EC thread has stopped", true);
        }
    }
    // Picks the keyboard up once another program lets go of it.
    let keyboard_missing = !state.connect_keyboard();
    let gpu = state.gpu_info();
    let mut battery = state.battery_status();
    let saver_on = state.battery_saver_is_on();
    let mut telemetry = board.lock();
    telemetry.keyboard_missing = keyboard_missing;
    telemetry.sensors = sensors;
    telemetry.gpu = gpu;
    // Power is only measured on request; keep the last measurement.
    battery.package_watts = telemetry.battery.package_watts;
    battery.system_watts = telemetry.battery.system_watts;
    telemetry.battery = battery;
    telemetry.battery_saver_on = saver_on;
    drop(telemetry);
    board.redraw();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_thread_sleeps_until_the_next_thing_is_due() {
        let now = Instant::now();
        let ago = |millis| now.checked_sub(Duration::from_millis(millis));
        assert_eq!(sleep_time(None, None, now), Duration::ZERO);
        assert_eq!(sleep_time(Some(now), None, now), STATUS_EVERY);
        assert_eq!(sleep_time(ago(400), None, now), Duration::from_millis(600));
        let soon = now + Duration::from_millis(33);
        assert_eq!(sleep_time(Some(now), Some(soon), now), Duration::from_millis(33));
    }
}
