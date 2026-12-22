//! For boots where the mode button moves nothing but a kernel log line.

use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};


/// Logged when the chassis button's handler (`_Q83` -> `PMSF`) aborts on
/// an Nvidia dGPU ACPI device (`NPCF`) that doesn't resolve on some boots.
/// Decided during early ACPI table parsing, so nothing here causes it.
///
/// On those boots the marker write never happens and this line is the only
/// evidence of a press. But it is NOT exclusive to them: the marker write
/// and the `NPCF` calls are separate statements in the same method, so a
/// press can update the marker *and* still abort. Acting on both then
/// double-counts every press — see `pending_fallback`.
const PMSF_ABORT_MARKER: &str = "Aborting method \\_SB.PC00.LPCB.EC0.PMSF due to previous error";

/// How long to wait for the power-limit path to claim a press before
/// assuming it won't. Not tied to the poll interval: the EC itself can take
/// ~1s to update the registers after a press, and the two signals arrive
/// in either order. Only costs anything on boots where the registers never
/// move at all, which is the only case this fallback is for.
pub(crate) const FALLBACK_GRACE: Duration = Duration::from_secs(2);

/// A press already handled by the marker path suppresses fallbacks for this
/// long afterwards. Needed because the two signals arrive out of order: the
/// marker is read on the next poll, while the abort line comes
/// through `journalctl -f`'s pipe about a second later. Cancelling a
/// *pending* fallback therefore isn't enough — by the time one is queued
/// the real path has usually already fired, leaving nothing to cancel, and
/// the queued rotation lands on top of a correct result.
pub(crate) const FALLBACK_SUPPRESS: Duration = Duration::from_secs(2);

/// The rotation the button cycles through. Only used by the fallback,
/// which can't tell which profile the press asked for — that died with the
/// aborted method — so it advances one step instead.
const BUTTON_CYCLE: &[(&str, &str)] =
    &[("power-saver", "Office"), ("balanced", "Balanced"), ("performance", "Turbo")];

pub(crate) fn next_in_cycle(current: Option<(&'static str, &'static str)>) -> (&'static str, &'static str) {
    let idx = current
        .and_then(|(p, _)| BUTTON_CYCLE.iter().position(|(cp, _)| *cp == p))
        .map(|i| (i + 1) % BUTTON_CYCLE.len())
        .unwrap_or(0);
    BUTTON_CYCLE[idx]
}

/// Profile name -> the static pair reconciliation needs in order to adopt it.
pub(crate) fn profile_label(profile: &str) -> Option<(&'static str, &'static str)> {
    BUTTON_CYCLE.iter().find(|(p, _)| *p == profile).copied()
}

/// One `()` per press. Debounced here, not in the caller: a single press
/// can log the line more than once via the `_Qxx` cascade.
pub(crate) fn spawn_pmsf_abort_watcher() -> mpsc::Receiver<()> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let child = Command::new("journalctl")
            .args(["-k", "-f", "-n", "0", "--no-pager"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn();
        let mut child = match child {
            Ok(c) => c,
            Err(e) => {
                log::error!(
                    "power: could not spawn `journalctl -k -f` for the PMSF-abort \
                     fallback (physical button won't work until this is fixed): {e}"
                );
                return;
            }
        };
        let Some(stdout) = child.stdout.take() else {
            log::error!("power: journalctl child had no stdout, PMSF-abort fallback disabled");
            return;
        };
        log::info!("power: PMSF-abort fallback watcher started (journalctl -k -f)");
        let mut last_sent = Instant::now() - Duration::from_secs(3600);
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if line.contains(PMSF_ABORT_MARKER) && last_sent.elapsed() >= Duration::from_millis(500) {
                last_sent = Instant::now();
                let _ = tx.send(());
            }
        }
        let _ = child.wait();
        log::warn!("power: journalctl -k -f exited, PMSF-abort fallback no longer active");
    });
    rx
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn button_cycle_advances_and_wraps() {
        assert_eq!(next_in_cycle(Some(("power-saver", "Office"))).0, "balanced");
        assert_eq!(next_in_cycle(Some(("balanced", "Balanced"))).0, "performance");
        assert_eq!(next_in_cycle(Some(("performance", "Turbo"))).0, "power-saver");
        // Unknown/absent current state starts at the top of the rotation.
        assert_eq!(next_in_cycle(None).0, "power-saver");
        assert_eq!(next_in_cycle(Some(("Battery", "Battery"))).0, "power-saver");
    }
}
