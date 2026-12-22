//! The background service: the only program that changes the hardware. It runs
//! the lighting and EC threads, follows the power source and the EC, acts on
//! the hotkeys, and answers windows and commands over a socket.

mod board;
mod command_queue;
mod custom_profile;
mod draw_watch;
mod ec_queue;
mod ec_worker;
mod gpu_worker;
mod hotkeys;
mod mode_button;
mod mode_change;
mod server;
mod worker;
mod worker_commands;

use std::sync::mpsc::{self, Sender};
use std::time::Duration;

use crate::messages::{Cmd, EcRequest};
use crate::sync;

/// How the outcome of one request goes back to whoever asked.
pub(crate) type Answer = Sender<Result<(), String>>;

/// One request, and where its outcome goes if anyone waits for it.
pub(crate) struct Job<Request> {
    pub(crate) request: Request,
    pub(crate) answer: Option<Answer>,
}

impl<Request> Job<Request> {
    pub(crate) fn unanswered(request: Request) -> Self {
        Self { request, answer: None }
    }
}

const SHUTDOWN_CHECK: Duration = Duration::from_millis(250);

/// Runs until `SIGTERM` or `SIGINT`.
pub fn run() -> Result<(), String> {
    let socket = server::bind()?;
    sync::shutdown::install_shutdown_handler();
    let board = board::Board::default();
    let cannot_start = |error: std::io::Error| format!("cannot start a thread: {error}");
    let (news, heard) = mpsc::channel();
    let (gpu, gpu_thread) = gpu_worker::spawn(board.clone()).map_err(cannot_start)?;
    let change = mode_change::ModeChange::new(news.clone(), gpu.clone());
    let (ec, ec_thread) = ec_worker::spawn(board.clone(), change).map_err(cannot_start)?;
    let (commands, hardware_thread) = worker::spawn(board.clone(), ec.clone()).map_err(cannot_start)?;
    let button_is_ours = hotkeys::spawn(board.clone(), ec.clone(), commands.clone());
    let follower = sync::spawn(button_is_ours, news, heard).map_err(cannot_start)?;
    server::serve(socket, server::Service { board, commands: commands.clone(), ec: ec.clone() })
        .map_err(cannot_start)?;

    while !sync::shutdown::requested() {
        std::thread::sleep(SHUTDOWN_CHECK);
    }
    log::info!("stopping");
    let panicked = |name: &str| log::error!("the {name} thread ended with a panic");
    if let Some(follower) = follower
        && follower.join().is_err()
    {
        panicked("power");
    }
    // After whatever is already waiting, so a write in progress finishes.
    if ec.send(Job::unanswered(EcRequest::Stop)).is_err() {
        log::error!("the EC thread had already stopped");
    }
    if commands.send(Job::unanswered(Cmd::Stop)).is_err() {
        log::error!("the hardware thread had already stopped");
    }
    if ec_thread.join().is_err() {
        panicked("EC");
    }
    // After the EC thread, whose last mode change it may still have to follow.
    if gpu.send(gpu_worker::GpuRequest::Stop).is_err() {
        log::error!("the GPU thread had already stopped");
    }
    if gpu_thread.join().is_err() {
        panicked("GPU");
    }
    if hardware_thread.join().is_err() {
        panicked("hardware");
    }
    if button_is_ours {
        mode_button::release();
    }
    server::remove_socket();
    Ok(())
}
