//! `control-center COMMAND`: the front end for shells and scripts.
//!
//! `status`, `describe` and every change print ONE JSON object; a failure sets
//! "error". `status` only reads, so it also works without the service. Changes
//! are carried out by the service, and the answer comes when they are done.

mod describe;
mod events;
pub(crate) mod status;
mod words;

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;

use serde_json::{Value, json};

use crate::protocol::{Request, socket_path};

pub(crate) const USAGE: &str = "usage: control-center [daemon | status | watch | describe | events [--codes] \
     | profile office|balanced|turbo|custom [0-4] | fan auto|boost|0-100 | kbd-brightness N \
     | kbd-color R G B | kbd-effect NAME [SPEED]]";

const NOT_RUNNING: &str = "the service is not running: systemctl --user start control-center.service";

fn failure(message: impl ToString) -> Value {
    json!({ "ok": false, "error": message.to_string() })
}

/// The service's socket, with `request` already sent.
fn ask(request: &Request) -> Result<BufReader<UnixStream>, String> {
    let mut stream = socket_path()
        .and_then(|path| UnixStream::connect(path).ok())
        .ok_or(NOT_RUNNING)?;
    let mut line = serde_json::to_string(request).map_err(|error| error.to_string())?;
    line.push('\n');
    stream.write_all(line.as_bytes()).map_err(|error| error.to_string())?;
    Ok(BufReader::new(stream))
}

/// Hand a change to the service and wait for the outcome.
fn change(request: &Request) -> Value {
    let answer = ask(request).and_then(|mut reader| {
        let mut line = String::new();
        reader.read_line(&mut line).map_err(|error| error.to_string())?;
        serde_json::from_str::<Value>(&line).map_err(|_| "the service did not answer".to_string())
    });
    answer.unwrap_or_else(failure)
}

/// Print a status line each time the service sends a new one.
fn watch() -> Result<(), String> {
    for line in ask(&Request::Watch)?.lines() {
        let line = line.map_err(|error| error.to_string())?;
        // An empty line only checks that we are still here.
        // Nobody reading any more is the normal end.
        if !line.is_empty() && writeln!(std::io::stdout(), "{line}").is_err() {
            return Ok(());
        }
    }
    Err("the service stopped".to_string())
}

/// Carry out a command and print what it says.
pub fn run(arguments: &[String]) {
    let words: Vec<&str> = arguments.iter().map(String::as_str).collect();
    let answer = match words.as_slice() {
        ["status"] => status::status(),
        ["describe"] => describe::describe(),
        ["watch"] => match watch() {
            Ok(()) => return,
            Err(error) => failure(error),
        },
        ["events"] => return events::run(false),
        ["events", "--codes"] => return events::run(true),
        other => match words::request(other) {
            Ok(request) => change(&request),
            Err(error) => failure(error),
        },
    };
    println!("{answer}");
}
