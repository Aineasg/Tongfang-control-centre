//! The window's side of the service: sends what was asked and keeps the newest
//! state the service published. Reconnects by itself.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::app::Board;
use crate::messages::Telemetry;
use crate::protocol::{Request, socket_path};

const UNIT: &str = "control-center.service";
const RETRY_AFTER: Duration = Duration::from_secs(2);

/// The connection, when there is one, and how many EC requests went into it.
#[derive(Default)]
struct Connection {
    stream: Mutex<Option<UnixStream>>,
    ec_sent: AtomicU64,
    /// Requests accepted and not yet written.
    unwritten: AtomicU64,
}

/// How long closing the window waits for the last clicks to be sent.
const LAST_WORDS: Duration = Duration::from_millis(500);

pub(crate) struct Link {
    requests: Sender<Request>,
    connection: Arc<Connection>,
}

impl Link {
    pub(crate) fn start(board: Board) -> std::io::Result<Self> {
        let connection = Arc::new(Connection::default());
        let (requests, waiting) = mpsc::channel::<Request>();
        // Its own thread, so a busy service never stalls a frame.
        let writing = Arc::clone(&connection);
        let writer_board = board.clone();
        std::thread::Builder::new().name("to-service".into()).spawn(move || {
            for request in waiting {
                if let Err(error) = write(&writing, &request)
                    && !matches!(request, Request::Drawn)
                {
                    writer_board.say(format!("Not sent to the service: {error}"), true);
                }
                writing.unwritten.fetch_sub(1, Ordering::SeqCst);
            }
        })?;
        let reading = Arc::clone(&connection);
        std::thread::Builder::new().name("from-service".into()).spawn(move || stay_connected(&reading, &board))?;
        Ok(Self { requests, connection })
    }

    pub(crate) fn send(&self, request: Request) {
        if matches!(request, Request::Ec(_)) {
            self.connection.ec_sent.fetch_add(1, Ordering::SeqCst);
        }
        self.connection.unwritten.fetch_add(1, Ordering::SeqCst);
        if self.requests.send(request).is_err() {
            log::error!("the sending thread has stopped");
        }
    }

    /// EC requests the service has not had yet when it published `seen`.
    pub(crate) fn not_yet_seen(&self, seen: u64) -> u64 {
        self.connection.ec_sent.load(Ordering::SeqCst).saturating_sub(seen)
    }
}

impl Drop for Link {
    fn drop(&mut self) {
        let started = Instant::now();
        while self.connection.unwritten.load(Ordering::SeqCst) > 0 && started.elapsed() < LAST_WORDS {
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

fn write_line(mut stream: &UnixStream, request: &Request) -> std::io::Result<()> {
    let mut line = serde_json::to_string(request)?;
    line.push('\n');
    stream.write_all(line.as_bytes())
}

fn write(connection: &Connection, request: &Request) -> std::io::Result<()> {
    let guard = connection.stream.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    match guard.as_ref() {
        Some(stream) => write_line(stream, request),
        None => Err(std::io::Error::other("the service is not running")),
    }
}

/// `None` when there is no service to talk to.
fn connect() -> Option<UnixStream> {
    let stream = UnixStream::connect(socket_path()?).ok()?;
    write_line(&stream, &Request::Window).ok()?;
    Some(stream)
}

fn stay_connected(connection: &Connection, board: &Board) {
    // Once: starting it is tried, and the trouble is said, only one time.
    let mut tried_to_start = false;
    let mut said = false;
    loop {
        let Some(stream) = connect() else {
            if !tried_to_start {
                tried_to_start = true;
                let started = Command::new("systemctl").args(["--user", "start", UNIT]).status();
                log::info!("starting {UNIT}: {started:?}");
            } else if !std::mem::replace(&mut said, true) {
                board.say(format!("The service is not running: systemctl --user status {UNIT}"), true);
                board.redraw();
            }
            std::thread::sleep(RETRY_AFTER);
            continue;
        };
        said = false;
        let reader = match stream.try_clone() {
            Ok(clone) => BufReader::new(clone),
            Err(error) => {
                log::error!("cannot read from the service: {error}");
                return;
            }
        };
        connection.ec_sent.store(0, Ordering::SeqCst);
        *connection.stream.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(stream);
        read_until_closed(reader, board);
        *connection.stream.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
        board.say("Lost the service; reconnecting", true);
        board.redraw();
        std::thread::sleep(RETRY_AFTER);
    }
}

fn read_until_closed(reader: impl BufRead, board: &Board) {
    for line in reader.lines() {
        let Ok(line) = line else { return };
        match serde_json::from_str::<Telemetry>(&line) {
            Ok(newest) => take(board, newest),
            Err(error) => log::warn!("the service sent something unreadable: {error}"),
        }
        board.redraw();
    }
}

/// Replace the shown state, keeping what only the window knows.
fn take(board: &Board, mut newest: Telemetry) {
    let mut shown = board.lock();
    let mut messages = std::mem::take(&mut shown.messages);
    messages.append(&mut newest.messages);
    newest.messages = messages;
    newest.frames_drawn = shown.frames_drawn;
    newest.bios_changed = shown.bios_changed;
    *shown = newest;
}
