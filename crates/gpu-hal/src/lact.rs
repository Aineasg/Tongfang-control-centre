//! Reads and sets the NVIDIA clock offsets through the LACT service, which
//! already runs on this laptop and applies them again at every start.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::thread;
use std::time::Duration;

use app_config::gpu::{
    CONFIRM_AFTER_MILLISECONDS, CORE_OFFSET_RANGE, LACT_SOCKET, MEMORY_OFFSET_RANGE,
    NVIDIA_ID_PREFIX, REPLY_TIMEOUT_SECONDS,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// Added on top of the card's own clocks, in LACT's units.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClockOffsets {
    pub core_mhz: i32,
    pub memory_mhz: i32,
}

/// The offsets LACT has for the NVIDIA card now.
pub fn read_offsets() -> Result<ClockOffsets, String> {
    read_at(Path::new(LACT_SOCKET))
}

/// Apply offsets and have LACT keep them. Takes a couple of seconds. `yours`
/// is what was set before this app: those values may be written back even when
/// they lie outside the app's own range.
pub fn write_offsets(offsets: ClockOffsets, yours: ClockOffsets) -> Result<(), String> {
    let wait = Duration::from_millis(CONFIRM_AFTER_MILLISECONDS);
    write_at(Path::new(LACT_SOCKET), offsets, yours, wait)
}

/// One request per connection: a line of JSON out, a line of JSON back.
fn ask(socket: &Path, request: Value) -> Result<Value, String> {
    let failed = |error: std::io::Error| format!("LACT service: {error}");
    let mut stream = UnixStream::connect(socket).map_err(failed)?;
    let timeout = Some(Duration::from_secs(REPLY_TIMEOUT_SECONDS));
    stream.set_read_timeout(timeout).map_err(failed)?;
    stream.set_write_timeout(timeout).map_err(failed)?;
    stream.write_all(format!("{request}\n").as_bytes()).map_err(failed)?;
    let mut line = String::new();
    BufReader::new(stream).read_line(&mut line).map_err(failed)?;
    let reply: Value = serde_json::from_str(&line)
        .map_err(|error| format!("LACT service sent no usable answer: {error}"))?;
    if reply["status"] != "ok" {
        return Err(format!("LACT refused: {}", reply["data"]));
    }
    Ok(reply["data"].clone())
}

fn nvidia_id(socket: &Path) -> Result<String, String> {
    let devices = ask(socket, json!({"command": "list_devices"}))?;
    let ids = devices.as_array().into_iter().flatten().filter_map(|device| device["id"].as_str());
    let mut nvidia = ids.filter(|id| id.starts_with(NVIDIA_ID_PREFIX));
    nvidia.next().map(str::to_string).ok_or_else(|| "LACT sees no NVIDIA card".to_string())
}

fn read_at(socket: &Path) -> Result<ClockOffsets, String> {
    let id = nvidia_id(socket)?;
    let config = ask(socket, json!({"command": "get_gpu_config", "args": {"id": id}}))?;
    // Keyed by performance state; the service keeps one figure under state 0.
    let offset = |name: &str| config[name]["0"].as_i64().unwrap_or(0) as i32;
    Ok(ClockOffsets {
        core_mhz: offset("gpu_clock_offsets"),
        memory_mhz: offset("mem_clock_offsets"),
    })
}

fn check(offsets: ClockOffsets, yours: ClockOffsets) -> Result<(), String> {
    let limits = [
        ("core", offsets.core_mhz, yours.core_mhz, CORE_OFFSET_RANGE),
        ("memory", offsets.memory_mhz, yours.memory_mhz, MEMORY_OFFSET_RANGE),
    ];
    for (name, value, own, (lowest, highest)) in limits {
        if value != own && !(lowest..=highest).contains(&value) {
            return Err(format!("{name} offset {value} is outside {lowest} to {highest}"));
        }
    }
    Ok(())
}

fn write_at(
    socket: &Path,
    offsets: ClockOffsets,
    yours: ClockOffsets,
    settle: Duration,
) -> Result<(), String> {
    check(offsets, yours)?;
    let id = nvidia_id(socket)?;
    let commands = json!([
        {"type": {"gpu_clock_offset": 0}, "value": offsets.core_mhz},
        {"type": {"mem_clock_offset": 0}, "value": offsets.memory_mhz},
    ]);
    let set = json!({"command": "batch_set_clocks_value", "args": {"id": id, "commands": commands}});
    ask(socket, set)?;
    // If the machine hangs here, LACT never hears "confirm" and keeps the old ones.
    thread::sleep(settle);
    ask(socket, json!({"command": "confirm_pending_config", "args": {"command": "confirm"}}))?;
    Ok(())
}

#[cfg(test)]
#[path = "lact_tests.rs"]
mod tests;
