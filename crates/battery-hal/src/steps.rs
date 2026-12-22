//! The individual optimization steps.
//!
//! Ported from `battery_optimize.fish`, minus everything to do with being a
//! boot-time oneshot: no systemd, no polkit, no `notify-send`, no AC-power
//! precondition that only warns. Each step is a plain function that reports
//! what it did, so the GUI can render a per-step result list instead of a
//! wall of shell output.
//!
//! Every step is written to be **reversible**: whatever it changes, it first
//! records into [`SavedState`]. The fish script had no revert path because a
//! reboot cleared everything; a button in a long-running GUI needs one.

mod cpu;
pub use cpu::*;
use std::path::Path;

use crate::originals::aspm_to_restore;
use crate::readings::on_battery;
use crate::sysfs::{self, WriteOutcome};
use crate::{SavedState, StepResult};
const ASPM_POLICY: &str = "/sys/module/pcie_aspm/parameters/policy";

/// Writes `value`, keeping `before` for Restore only if the write happened:
/// a refused one would make Restore fail on a setting that never changed.
fn change(path: &Path, before: Option<String>, value: &str, saved: &mut SavedState) -> WriteOutcome {
    let outcome = sysfs::write_str(path, value);
    if outcome == WriteOutcome::Applied {
        saved.remember(path, before);
    }
    outcome
}

/// Fold a set of per-file outcomes into one step result.
fn summarize(name: &str, outcomes: &[WriteOutcome], unit: &str) -> StepResult {
    let applied = outcomes.iter().filter(|o| **o == WriteOutcome::Applied).count();
    let denied = outcomes.iter().filter(|o| **o == WriteOutcome::Denied).count();
    let failed = outcomes.iter().filter(|o| **o == WriteOutcome::Failed).count();

    if outcomes.is_empty() {
        return StepResult::skipped(name, "no such interface on this system");
    }
    if denied > 0 && applied == 0 {
        return StepResult::denied(name, format!("permission denied on {denied} {unit}"));
    }
    if applied == 0 {
        return StepResult::failed(name, format!("no {unit} accepted the write ({failed} failed)"));
    }
    let mut detail = format!("{applied} {unit}");
    if denied + failed > 0 {
        detail.push_str(&format!(" ({denied} denied, {failed} failed)"));
    }
    StepResult::ok(name, detail)
}

fn current_aspm(raw: &str) -> Option<String> {
    raw.split_whitespace()
        .find(|t| t.starts_with('[') && t.ends_with(']'))
        .map(|t| t.trim_matches(['[', ']']).to_string())
}

pub fn pcie_aspm(policy: &str, saved: &mut SavedState) -> StepResult {
    const NAME: &str = "PCIe ASPM";
    let Some(raw) = sysfs::read_str(ASPM_POLICY) else {
        return StepResult::skipped(NAME, "ASPM policy not exposed");
    };
    let unplugged = on_battery();
    let before = current_aspm(&raw).map(|now| aspm_to_restore(now, unplugged));
    match change(Path::new(ASPM_POLICY), before, policy, saved) {
        WriteOutcome::Applied => StepResult::ok(NAME, policy.to_string()),
        WriteOutcome::Denied => StepResult::denied(NAME, "permission denied"),
        _ => StepResult::failed(NAME, "rejected (may need pcie_aspm=force)"),
    }
}

pub fn pcie_runtime_pm(saved: &mut SavedState) -> StepResult {
    let mut paths = sysfs::glob("/sys/bus/pci/devices/0000:00:0*/power/control");

    // Also cover child bridges with no driver bound (empty slots).
    for ctl in sysfs::glob("/sys/bus/pci/devices/0000:0*/power/control") {
        let has_driver = ctl.parent().and_then(|p| p.parent()).map(|d| d.join("driver").exists());
        if has_driver == Some(false) && !paths.contains(&ctl) {
            paths.push(ctl);
        }
    }

    let outcomes = paths
        .iter()
        .map(|p| {
            change(p, sysfs::read_str(p), "auto", saved)
        })
        .collect::<Vec<_>>();
    summarize("PCIe runtime PM", &outcomes, "ports/bridges")
}

pub fn nvme_runtime_pm(saved: &mut SavedState) -> StepResult {
    let mut outcomes = Vec::new();
    for ctrl in sysfs::glob("/sys/class/nvme/nvme*/device") {
        let ctl = ctrl.join("power/control");
        if ctl.exists() {
            outcomes.push(change(&ctl, sysfs::read_str(&ctl), "auto", saved));
        }
    }
    summarize("NVMe runtime PM", &outcomes, "controllers")
}

/// APST is configured at probe time via the `nvme_core.default_ps_max_latency_us`
/// boot parameter, so it cannot be toggled live — this only reports it.
pub fn apst_status() -> Option<String> {
    let params = sysfs::read_str("/proc/cmdline")?;
    let set = params.contains("nvme_core.default_ps_max_latency_us");
    Some(match set {
        true => "APST latency set via kernel cmdline".to_string(),
        false => "APST default (set nvme_core.default_ps_max_latency_us to tune)".to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_setting_that_was_changed_is_kept_for_restore() {
        let folder = std::env::temp_dir().join(format!("battery-change-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let allowed = folder.join("allowed");
        let refused = folder.join("refused");
        std::fs::write(&allowed, "old").unwrap();
        std::fs::write(&refused, "old").unwrap();
        let mut permissions = std::fs::metadata(&refused).unwrap().permissions();
        permissions.set_readonly(true);
        std::fs::set_permissions(&refused, permissions).unwrap();

        let mut saved = SavedState::default();
        let changed = change(&allowed, Some("old".into()), "new", &mut saved);
        let denied = change(&refused, Some("old".into()), "new", &mut saved);
        std::fs::remove_dir_all(&folder).unwrap();

        assert_eq!((changed, denied), (WriteOutcome::Applied, WriteOutcome::Denied));
        assert_eq!(saved.files.len(), 1, "{:?}", saved.files);
    }

    #[test]
    fn extracts_bracketed_aspm_policy() {
        let raw = "default performance [powersave] powersupersave";
        assert_eq!(current_aspm(raw).as_deref(), Some("powersave"));
    }

    #[test]
    fn aspm_without_brackets_is_none() {
        assert_eq!(current_aspm("default performance"), None);
    }
}
