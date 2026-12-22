//! The system power profile, over D-Bus.

use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
use std::sync::mpsc::Sender;

use crate::news::News;

// power-profiles-daemon is reached over the system bus with `busctl`: the
// `powerprofilesctl` script is Python and can abort, which left this daemon
// without an answer. The daemon's bus name doubles as its interface name.
const PROFILES_NAME: &str = "org.freedesktop.UPower.PowerProfiles";
const PROFILES_PATH: &str = "/org/freedesktop/UPower/PowerProfiles";
const PROFILES_PROPERTY: &str = "ActiveProfile";

/// `busctl` prints a string property with its type: `s "balanced"`.
fn parse_profile_reply(reply: &str) -> Option<String> {
    let value = reply.trim().strip_prefix("s \"")?.strip_suffix('"')?;
    Some(value.to_string())
}

/// `None` means "can't tell, don't act" — never evidence of drift.
pub(crate) fn current_system_profile() -> Option<String> {
    let output = Command::new("busctl")
        .args(["get-property", PROFILES_NAME, PROFILES_PATH, PROFILES_NAME, PROFILES_PROPERTY])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    parse_profile_reply(&String::from_utf8_lossy(&output.stdout))
}

/// Tells of every change anyone makes, so a pick in the shell is seen at once.
/// Without `gdbus` the slow pass still finds it.
pub(crate) fn spawn_profile_watcher(news: Sender<News>) {
    std::thread::spawn(move || {
        let child = Command::new("gdbus")
            .args(["monitor", "--system", "--dest", PROFILES_NAME, "--object-path", PROFILES_PATH])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn();
        let output = match child {
            Ok(mut child) => child.stdout.take(),
            Err(error) => {
                log::warn!("power: cannot watch the system profile: {error}");
                return;
            }
        };
        let Some(output) = output else { return };
        for line in BufReader::new(output).lines().map_while(Result::ok) {
            if line.contains(PROFILES_PROPERTY) && news.send(News::ProfileChanged).is_err() {
                return;
            }
        }
    });
}

pub(crate) fn set_profile(profile: &str, label: &str) {
    let ok = Command::new("busctl")
        .args(["set-property", PROFILES_NAME, PROFILES_PATH, PROFILES_NAME, PROFILES_PROPERTY])
        .args(["s", profile])
        .status()
        .map(|s| s.success())
        .unwrap_or(false);

    if !ok {
        log::error!("power: setting the system profile to {profile} failed");
        return;
    }
    log::info!("power: EC mode -> {label}, system profile -> {profile}");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_profile_reply_is_read_out_of_its_typed_form() {
        assert_eq!(parse_profile_reply("s \"balanced\"\n").as_deref(), Some("balanced"));
        assert_eq!(parse_profile_reply("u 3\n"), None);
        assert_eq!(parse_profile_reply(""), None);
    }
}
