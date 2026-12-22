use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixListener;
use std::path::PathBuf;
use std::sync::mpsc;
use std::thread;

use super::*;

/// A pretend LACT service that answers `replies` in order and records requests.
fn fake_daemon(name: &str, replies: Vec<&'static str>) -> (PathBuf, mpsc::Receiver<Value>) {
    let path = std::env::temp_dir().join(format!("lact-{}-{name}.sock", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let listener = UnixListener::bind(&path).expect("bind");
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        for reply in replies {
            let (stream, _) = listener.accept().expect("accept");
            let mut line = String::new();
            BufReader::new(&stream).read_line(&mut line).expect("read");
            sender.send(serde_json::from_str(&line).expect("json")).expect("send");
            writeln!(&stream, "{reply}").expect("write");
        }
    });
    (path, receiver)
}

const DEVICES: &str = r#"{"status":"ok","data":[{"id":"8086:1"},{"id":"10DE:2"}]}"#;
const OK: &str = r#"{"status":"ok","data":5}"#;

#[test]
fn reads_the_offsets_of_the_nvidia_card() {
    let config = r#"{"status":"ok","data":{"gpu_clock_offsets":{"0":130},"mem_clock_offsets":{"0":1500}}}"#;
    let (path, asked) = fake_daemon("read", vec![DEVICES, config]);
    assert_eq!(read_at(&path), Ok(ClockOffsets { core_mhz: 130, memory_mhz: 1500 }));
    assert_eq!(asked.recv().expect("first")["command"], "list_devices");
    assert_eq!(asked.recv().expect("second")["args"]["id"], "10DE:2");
}

#[test]
fn no_saved_offsets_read_as_zero() {
    let (path, _asked) = fake_daemon("none", vec![DEVICES, r#"{"status":"ok","data":null}"#]);
    assert_eq!(read_at(&path), Ok(ClockOffsets { core_mhz: 0, memory_mhz: 0 }));
}

#[test]
fn sets_both_offsets_then_confirms() {
    let (path, asked) = fake_daemon("set", vec![DEVICES, OK, OK]);
    let offsets = ClockOffsets { core_mhz: 150, memory_mhz: 1500 };
    assert_eq!(write_at(&path, offsets, ClockOffsets { core_mhz: 0, memory_mhz: 0 }, Duration::ZERO), Ok(()));
    asked.recv().expect("list");
    let set = asked.recv().expect("set");
    assert_eq!(set["command"], "batch_set_clocks_value");
    let commands = serde_json::json!([
        {"type": {"gpu_clock_offset": 0}, "value": 150},
        {"type": {"mem_clock_offset": 0}, "value": 1500},
    ]);
    assert_eq!(set["args"]["commands"], commands);
    let confirm = asked.recv().expect("confirm");
    assert_eq!(confirm["command"], "confirm_pending_config");
    assert_eq!(confirm["args"]["command"], "confirm");
}

#[test]
fn a_refusal_is_reported_and_not_confirmed() {
    let refusal = r#"{"status":"error","data":{"description":"Could not apply settings"}}"#;
    let (path, _asked) = fake_daemon("refused", vec![DEVICES, refusal]);
    let offsets = ClockOffsets { core_mhz: 150, memory_mhz: 0 };
    let error = write_at(&path, offsets, ClockOffsets { core_mhz: 0, memory_mhz: 0 }, Duration::ZERO).expect_err("refused");
    assert!(error.contains("Could not apply settings"), "{error}");
}

#[test]
fn offsets_outside_the_sliders_never_reach_the_service() {
    let nowhere = PathBuf::from("/nonexistent");
    let offsets = ClockOffsets { core_mhz: 900, memory_mhz: 0 };
    let error = write_at(&nowhere, offsets, ClockOffsets { core_mhz: 0, memory_mhz: 0 }, Duration::ZERO).expect_err("refused");
    assert!(error.contains("outside"), "{error}");
}

#[test]
fn your_own_offsets_may_be_written_back_but_no_other_outsiders() {
    let yours = ClockOffsets { core_mhz: -100, memory_mhz: 3000 };
    assert_eq!(check(yours, yours), Ok(()));
    assert_eq!(check(ClockOffsets { core_mhz: 150, ..yours }, yours), Ok(()));
    assert!(check(ClockOffsets { core_mhz: -50, ..yours }, yours).is_err());
}
