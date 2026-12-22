//! The socket: windows get the state, commands get an answer, watchers get the
//! status line. Only this user can connect.

use std::fs::{self, Permissions};
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender};
use std::time::Duration;

use crate::commands::status;
use crate::messages::{Cmd, EcRequest};
use crate::protocol::{Reply, Request, socket_path};
use crate::service::board::Board;
use crate::service::mode_change::still_new;
use crate::service::Job;

/// Longer than any request a real window or command sends.
const LONGEST_LINE: u64 = 256 * 1024;
/// The state is sent at least this often, and never faster than `FASTEST`.
const WINDOW_EVERY: Duration = Duration::from_secs(1);
const FASTEST: Duration = Duration::from_millis(25);
/// How often a watcher's status is worked out when nothing was done.
const WATCH_EVERY: Duration = Duration::from_secs(3);
const ANSWER_WITHIN: Duration = Duration::from_secs(60);

pub(crate) struct Service {
    pub(crate) board: Board,
    pub(crate) commands: Sender<Job<Cmd>>,
    pub(crate) ec: Sender<Job<EcRequest>>,
}

pub(crate) fn bind() -> Result<UnixListener, String> {
    let path = socket_path().ok_or("XDG_RUNTIME_DIR is not set")?;
    if UnixStream::connect(&path).is_ok() {
        return Err("the service is already running".to_string());
    }
    // Left behind by a service that was killed.
    let _ = fs::remove_file(&path);
    let listener = UnixListener::bind(&path).map_err(|error| format!("{}: {error}", path.display()))?;
    fs::set_permissions(&path, Permissions::from_mode(0o600))
        .map_err(|error| format!("{}: {error}", path.display()))?;
    Ok(listener)
}

pub(crate) fn remove_socket() {
    if let Some(path) = socket_path()
        && let Err(error) = fs::remove_file(&path)
    {
        log::warn!("could not remove {}: {error}", path.display());
    }
}

/// Answer connections, each on its own thread.
pub(crate) fn serve(listener: UnixListener, service: Service) -> std::io::Result<()> {
    let service = Arc::new(service);
    std::thread::Builder::new().name("socket".into()).spawn(move || {
        for stream in listener.incoming() {
            match stream {
                Ok(stream) => {
                    let service = Arc::clone(&service);
                    std::thread::spawn(move || connection(&service, &stream));
                }
                Err(error) => log::warn!("a connection failed: {error}"),
            }
        }
    })?;
    Ok(())
}

/// What one window connection keeps.
#[derive(Default)]
struct Window {
    ec_seen: AtomicU64,
    closed: AtomicBool,
}

fn send_line(mut stream: &UnixStream, value: &impl serde::Serialize) -> std::io::Result<()> {
    let mut line = serde_json::to_string(value)?;
    line.push('\n');
    stream.write_all(line.as_bytes())
}

fn connection(service: &Service, stream: &UnixStream) {
    let mut reader = BufReader::new(stream);
    let mut window: Option<Arc<Window>> = None;
    loop {
        let mut line = String::new();
        match (&mut reader).take(LONGEST_LINE).read_line(&mut line) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
        let request = match serde_json::from_str::<Request>(&line) {
            Ok(request) => request,
            Err(error) => {
                log::warn!("unreadable request: {error}");
                break;
            }
        };
        match request {
            Request::Window => window = start_window(service, stream),
            Request::Drawn => service.board.lock().frames_drawn += 1,
            Request::Watch => {
                watch(service, stream);
                break;
            }
            other => {
                let result = dispatch(service, other, window.as_deref());
                if window.is_none() && send_line(stream, &Reply::from(result)).is_err() {
                    break;
                }
            }
        }
    }
    if let Some(window) = window {
        window.closed.store(true, Ordering::SeqCst);
    }
}

fn start_window(service: &Service, stream: &UnixStream) -> Option<Arc<Window>> {
    let window = Arc::new(Window::default());
    let writing = match stream.try_clone() {
        Ok(stream) => stream,
        Err(error) => {
            log::warn!("cannot answer a window: {error}");
            return None;
        }
    };
    if service.commands.send(Job::unanswered(Cmd::ReconnectDevices)).is_err() {
        log::warn!("the hardware thread has stopped");
    }
    // Counts as a drawn frame, so readings start at once.
    service.board.lock().frames_drawn += 1;
    let board = service.board.clone();
    let shared = Arc::clone(&window);
    std::thread::spawn(move || {
        let mut seen = 0;
        while !shared.closed.load(Ordering::SeqCst) {
            // Read first: a request counted here is already in the state below.
            let ec_seen = shared.ec_seen.load(Ordering::SeqCst);
            let mut telemetry = {
                let mut published = board.lock();
                let messages = std::mem::take(&mut published.messages);
                let mut copy = published.clone();
                copy.messages = messages;
                copy
            };
            telemetry.ec_seen = ec_seen;
            telemetry.just_written = still_new(telemetry.written);
            if send_line(&writing, &telemetry).is_err() {
                return;
            }
            std::thread::sleep(FASTEST);
            board.wait_for_change(&mut seen, WINDOW_EVERY);
        }
    });
    Some(window)
}

/// The status line now, and again each time it differs.
fn watch(service: &Service, stream: &UnixStream) {
    let mut seen = 0;
    let mut last = String::new();
    loop {
        let line = status::status().to_string();
        // A quiet line still checks that someone is listening.
        let text = if line == last { "\n".to_string() } else { format!("{line}\n") };
        last = line;
        if (&*stream).write_all(text.as_bytes()).is_err() {
            return;
        }
        std::thread::sleep(FASTEST);
        service.board.wait_for_change(&mut seen, WATCH_EVERY);
    }
}

/// Refuse values the hardware code does not expect.
fn check(request: &Request) -> Result<(), String> {
    let brightest = app_config::MAX_BRIGHTNESS;
    let in_range = |values: &[u8]| values.iter().all(|&value| value <= brightest);
    let ok = match request {
        Request::Command(Cmd::KeyboardBrightness(level)) => in_range(&[*level]),
        Request::Command(Cmd::KeyboardFill(red, green, blue) | Cmd::KeyboardStartup(red, green, blue)) => {
            in_range(&[*red, *green, *blue])
        }
        Request::Command(Cmd::KeyboardZones(zones)) => {
            zones.iter().all(|&(_, red, green, blue)| in_range(&[red, green, blue]))
        }
        Request::Ec(EcRequest::FanSpeed(percent)) => *percent <= ec_hal::FAN_SPEED_MAX,
        Request::Ec(EcRequest::ApplySlot(slot) | EcRequest::ApplyCustom { slot, .. }) => {
            *slot < app_config::limits::CUSTOM_SLOTS
        }
        _ => true,
    };
    if ok { Ok(()) } else { Err("a value is out of range".to_string()) }
}

/// Pass a request to its thread. A window does not wait; a command does.
fn dispatch(service: &Service, request: Request, window: Option<&Window>) -> Result<(), String> {
    check(&request)?;
    let (answer, outcome) = mpsc::channel();
    let answer = window.is_none().then_some(answer);
    let stopped = |_| "the service is stopping".to_string();
    match request {
        Request::Command(command) => {
            mark_busy(&service.board, &command);
            service.commands.send(Job { request: command, answer }).map_err(|_| stopped(()))?;
        }
        Request::Ec(request) => {
            service.board.lock().queued += 1;
            if let Some(window) = window {
                window.ec_seen.fetch_add(1, Ordering::SeqCst);
            }
            service.ec.send(Job { request, answer }).map_err(|_| stopped(()))?;
        }
        Request::Window | Request::Drawn | Request::Watch => return Ok(()),
    }
    service.board.redraw();
    if window.is_some() {
        return Ok(());
    }
    // A dropped sender means a newer request replaced this one before it ran.
    match outcome.recv_timeout(ANSWER_WITHIN) {
        Ok(result) => result,
        Err(mpsc::RecvTimeoutError::Disconnected) => Ok(()),
        Err(mpsc::RecvTimeoutError::Timeout) => Err("the service did not answer in time".to_string()),
    }
}

/// The window marks these busy when it asks; the state sent back must agree.
fn mark_busy(board: &Board, command: &Cmd) {
    let mut telemetry = board.lock();
    match command {
        Cmd::BatteryOptimize(_) | Cmd::BatteryRestore | Cmd::BatteryMeasurePower => {
            telemetry.battery_busy = true;
        }
        _ => {}
    }
}

#[cfg(test)]
#[path = "server_tests.rs"]
mod tests;
