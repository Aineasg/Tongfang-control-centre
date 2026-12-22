//! The socket against stand-ins for the hardware threads: nothing here touches
//! the machine.

use std::path::PathBuf;
use std::sync::mpsc::Receiver;

use super::*;
use crate::messages::Telemetry;

struct Fake {
    path: PathBuf,
    board: Board,
    commands: Receiver<Job<Cmd>>,
    ec: Receiver<Job<EcRequest>>,
}

fn start(name: &str) -> Fake {
    let path = std::env::temp_dir().join(format!("cc-{}-{name}.sock", std::process::id()));
    let _ = fs::remove_file(&path);
    let listener = UnixListener::bind(&path).expect("bind");
    let board = Board::default();
    let (commands, command_jobs) = mpsc::channel();
    let (ec, ec_jobs) = mpsc::channel();
    serve(listener, Service { board: board.clone(), commands, ec }).expect("serve");
    Fake { path, board, commands: command_jobs, ec: ec_jobs }
}

fn send(fake: &Fake, lines: &[&str]) -> BufReader<UnixStream> {
    let mut stream = UnixStream::connect(&fake.path).expect("connect");
    for line in lines {
        writeln!(stream, "{line}").expect("send");
    }
    stream.set_read_timeout(Some(Duration::from_secs(5))).expect("timeout");
    BufReader::new(stream)
}

fn read(reader: &mut BufReader<UnixStream>) -> String {
    let mut line = String::new();
    reader.read_line(&mut line).expect("a line");
    line.trim().to_string()
}

const PATIENCE: Duration = Duration::from_secs(5);

#[test]
fn a_command_waits_for_the_outcome() {
    let fake = start("command");
    let mut reader = send(&fake, &[r#"{"Ec":{"FanSpeed":40}}"#]);
    let job = fake.ec.recv_timeout(PATIENCE).expect("job");
    assert!(matches!(job.request, EcRequest::FanSpeed(40)));
    job.answer.expect("waits").send(Err("EC busy".to_string())).expect("answer");
    assert_eq!(read(&mut reader), r#"{"ok":false,"error":"EC busy"}"#);
}

#[test]
fn a_replaced_request_counts_as_done() {
    let fake = start("replaced");
    let mut reader = send(&fake, &[r#"{"Command":{"KeyboardBrightness":20}}"#]);
    drop(fake.commands.recv_timeout(PATIENCE).expect("job"));
    assert_eq!(read(&mut reader), r#"{"ok":true}"#);
}

#[test]
fn values_out_of_range_never_reach_a_thread() {
    let fake = start("range");
    for line in [
        r#"{"Command":{"KeyboardBrightness":51}}"#,
        r#"{"Command":{"KeyboardFill":[0,99,0]}}"#,
        r#"{"Ec":{"FanSpeed":101}}"#,
        r#"{"Ec":{"ApplySlot":5}}"#,
    ] {
        let mut reader = send(&fake, &[line]);
        assert_eq!(read(&mut reader), r#"{"ok":false,"error":"a value is out of range"}"#, "{line}");
    }
    assert!(fake.ec.try_recv().is_err() && fake.commands.try_recv().is_err());
}

#[test]
fn only_the_service_itself_can_say_stop_or_press_the_button() {
    let fake = start("private");
    for line in [r#"{"Ec":"Stop"}"#, r#"{"Ec":"ModeButton"}"#, r#"{"Command":"Stop"}"#] {
        let mut reader = send(&fake, &[line]);
        assert_eq!(read(&mut reader), "", "closed without an answer: {line}");
    }
    assert!(fake.ec.try_recv().is_err() && fake.commands.try_recv().is_err());
}

#[test]
fn a_window_gets_the_state_and_its_requests_are_counted() {
    let fake = start("window");
    {
        let mut telemetry = fake.board.lock();
        telemetry.keyboard_frame = Some([((1, 2), (3, 4, 5))].into_iter().collect());
        telemetry.keyboard_colors.insert(7, (1, 2, 3));
    }
    let mut reader = send(&fake, &[r#""Window""#, r#"{"Ec":"ReadModeState"}"#]);
    let reconnect = fake.commands.recv_timeout(PATIENCE).expect("job");
    assert!(matches!(reconnect.request, Cmd::ReconnectDevices), "a window looks for new devices");
    let job = fake.ec.recv_timeout(PATIENCE).expect("job");
    assert!(job.answer.is_none(), "a window does not wait");
    let state = loop {
        let state: Telemetry = serde_json::from_str(&read(&mut reader)).expect("state");
        if state.ec_seen == 1 {
            break state;
        }
    };
    assert_eq!(state.queued, 1);
    assert_eq!(state.keyboard_colors[&7], (1, 2, 3));
    assert_eq!(state.keyboard_frame.expect("frame")[&(1, 2)], (3, 4, 5));
}
