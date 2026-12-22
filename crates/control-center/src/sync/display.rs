//! The built-in panel's refresh rate, through Hyprland.

use std::path::PathBuf;
use std::process::Command;

/// The built-in panel only; an attached external monitor is left alone.
///
/// `restore_refresh` is the panel's highest *advertised* rate, not the one
/// active at capture time — otherwise a daemon killed on battery leaves
/// 60Hz behind for the next run to record as "the original", forever.
pub(crate) struct EdpMonitor {
    name: String,
    resolution: String,
    pub(crate) restore_refresh: String,
}

/// A `hyprctl` pointed at the running Hyprland, found at call time.
///
/// Inheriting `HYPRLAND_INSTANCE_SIGNATURE` does NOT work (2026-09-23):
/// with linger on, this unit starts at boot, the ExecStartPre releases it at
/// login, and Hyprland only imports its signature into the --user
/// manager after that — so the process never had it, `hyprctl monitors`
/// failed, and the panel stayed at 300Hz on battery. A Hyprland restart
/// would stale an inherited one the same way. So: keep the inherited
/// signature only while its socket exists, else take the newest live
/// `$XDG_RUNTIME_DIR/hypr/<sig>/.socket.sock`.
fn hyprctl() -> Command {
    let mut cmd = Command::new("hyprctl");
    let runtime = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(format!("/run/user/{}", unsafe { libc::getuid() })));
    let hypr = runtime.join("hypr");
    let inherited_ok = std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE")
        .is_some_and(|sig| hypr.join(sig).join(".socket.sock").exists());
    if !inherited_ok {
        let newest = std::fs::read_dir(&hypr).ok().and_then(|entries| {
            entries
                .flatten()
                .filter(|e| e.path().join(".socket.sock").exists())
                .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.file_name())))
                .max_by_key(|(mtime, _)| *mtime)
                .map(|(_, sig)| sig)
        });
        if let Some(sig) = newest {
            cmd.env("HYPRLAND_INSTANCE_SIGNATURE", sig);
        }
    }
    cmd.env("XDG_RUNTIME_DIR", runtime);
    cmd
}

pub(crate) fn current_edp_monitor() -> Option<EdpMonitor> {
    let output = hyprctl().arg("monitors").output().ok()?;
    if !output.status.success() {
        return None;
    }
    parse_edp_monitor(&String::from_utf8_lossy(&output.stdout))
}

/// Split out so the string handling is testable without a compositor.
fn parse_edp_monitor(text: &str) -> Option<EdpMonitor> {
    let mut in_edp_block = false;
    let mut name = String::new();
    let mut resolution = String::new();
    let mut active_refresh = String::new();
    let mut modes_line = String::new();

    for line in text.lines() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("Monitor ") {
            let n = rest.split_whitespace().next().unwrap_or("");
            in_edp_block = n.starts_with("eDP");
            if in_edp_block {
                name = n.to_string();
            }
            continue;
        }
        if !in_edp_block {
            continue;
        }
        if let Some(modes) = t.strip_prefix("availableModes: ") {
            modes_line = modes.to_string();
        } else if let Some((res_rate, _pos)) = t.split_once(" at ")
            && let Some((res, rate)) = res_rate.split_once('@') {
                resolution = res.to_string();
                active_refresh = rate.to_string();
            }
    }

    if name.is_empty() || resolution.is_empty() {
        return None;
    }

    // `availableModes: 2560x1600@240.00Hz 2560x1600@60.00Hz`
    let restore_refresh = modes_line
        .split_whitespace()
        .filter_map(|m| m.strip_prefix(&format!("{resolution}@"))?.strip_suffix("Hz"))
        .filter_map(|hz| hz.parse::<f64>().ok().map(|v| (v, hz)))
        .max_by(|(a, _), (b, _)| a.total_cmp(b))
        .map(|(_, hz)| hz.to_string())
        .unwrap_or(active_refresh);

    Some(EdpMonitor { name, resolution, restore_refresh })
}

/// Hyprland 0.56's config is Lua, so `hyprctl keyword monitor` no longer
/// works ("can't work with non-legacy parsers"). Passing only
/// `output`/`mode` leaves scale, position and VRR untouched.
pub(crate) fn set_edp_refresh(mon: &EdpMonitor, refresh: &str) {
    let lua = format!(
        r#"hl.monitor({{ output = "{}", mode = "{}@{}" }})"#,
        mon.name, mon.resolution, refresh
    );
    match hyprctl().args(["eval", &lua]).status() {
        Ok(s) if s.success() => {}
        Ok(s) => log::error!("power: `hyprctl eval {lua}` exited with {s}"),
        Err(e) => log::error!("power: could not run hyprctl: {e}"),
    }
}

/// Lowers the ceiling for when the screen is actually updating; VRR
/// already handles the idle case on its own.
pub(crate) const BATTERY_REFRESH_HZ: &str = "60";

#[cfg(test)]
mod tests {
    use super::*;

    /// Real `hyprctl monitors` output, trimmed to the parsed fields.
    const HYPRCTL_240HZ: &str = "\
Monitor eDP-1 (ID 0):
\t2560x1600@240.00000 at 0x0
\tdescription: BOE NE160QDM-NZL
\tscale: 1.6
\tvrr: true
\tavailableModes: 2560x1600@240.00Hz 2560x1600@60.00Hz ";

    /// The state a killed-on-battery daemon leaves behind.
    const HYPRCTL_60HZ: &str = "\
Monitor eDP-1 (ID 0):
\t2560x1600@60.00000 at 0x0
\tdescription: BOE NE160QDM-NZL
\tscale: 1.6
\tvrr: true
\tavailableModes: 2560x1600@240.00Hz 2560x1600@60.00Hz ";

    #[test]
    fn parses_name_and_resolution() {
        let mon = parse_edp_monitor(HYPRCTL_240HZ).expect("should find eDP-1");
        assert_eq!(mon.name, "eDP-1");
        assert_eq!(mon.resolution, "2560x1600");
    }

    #[test]
    fn restore_refresh_is_the_highest_advertised_mode() {
        let mon = parse_edp_monitor(HYPRCTL_240HZ).expect("should find eDP-1");
        assert_eq!(mon.restore_refresh, "240.00");
    }

    /// Parsing while already at 60Hz must still yield 240, or a daemon
    /// killed on battery makes 60Hz permanent.
    #[test]
    fn restore_refresh_ignores_the_currently_active_rate() {
        let mon = parse_edp_monitor(HYPRCTL_60HZ).expect("should find eDP-1");
        assert_eq!(mon.restore_refresh, "240.00");
    }

    #[test]
    fn falls_back_to_active_rate_when_modes_are_missing() {
        let text = "Monitor eDP-1 (ID 0):\n\t2560x1600@240.00000 at 0x0\n\tscale: 1.6";
        let mon = parse_edp_monitor(text).expect("should find eDP-1");
        assert_eq!(mon.restore_refresh, "240.00000");
    }

    #[test]
    fn ignores_non_edp_outputs() {
        let text = "\
Monitor DP-1 (ID 1):
\t3840x2160@60.00000 at 0x0
\tavailableModes: 3840x2160@60.00Hz ";
        assert!(parse_edp_monitor(text).is_none());
    }

    /// An external display must not leak its modes into the panel's.
    #[test]
    fn picks_the_edp_block_when_another_output_is_attached() {
        let text = format!("Monitor DP-1 (ID 1):\n\t3840x2160@60.00000 at 0x0\n\tavailableModes: 3840x2160@60.00Hz \n{HYPRCTL_240HZ}");
        let mon = parse_edp_monitor(&text).expect("should find eDP-1");
        assert_eq!(mon.name, "eDP-1");
        assert_eq!(mon.restore_refresh, "240.00");
    }
}
