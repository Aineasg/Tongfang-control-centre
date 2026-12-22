//! A short desktop notification for a key press; the shell draws it.

use std::process::Command;

const SHOWN_MILLISECONDS: &str = "2000";

/// One place on screen: a new message replaces the one before it.
#[derive(Default)]
pub(crate) struct Popup {
    previous: Option<u32>,
}

impl Popup {
    pub(crate) fn show(&mut self, title: &str, body: &str) {
        let mut command = Command::new("notify-send");
        command.args(["--app-name=Control Center", "--transient", "--print-id"]);
        command.args(["--expire-time", SHOWN_MILLISECONDS]);
        if let Some(previous) = self.previous {
            command.arg(format!("--replace-id={previous}"));
        }
        match command.args([title, body]).output() {
            Ok(output) => self.previous = String::from_utf8_lossy(&output.stdout).trim().parse().ok(),
            Err(error) => log::warn!("cannot show a notification: {error}"),
        }
    }
}
