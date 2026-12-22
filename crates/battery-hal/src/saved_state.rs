//! The values from before optimizing, kept in the database so Restore works later.

use std::collections::BTreeMap;
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

// ═══════════════════════════════════════════════════════════════════════════
// Saved state / restore
// ═══════════════════════════════════════════════════════════════════════════

/// Previous values captured before an optimization run.
///
/// Saved in the database so restore survives an app restart — without that,
/// closing the GUI would strand the machine on 1 P-core until reboot.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SavedState {
    /// sysfs path → prior contents.
    pub files: BTreeMap<String, String>,
    /// logical CPU → was it online.
    pub cpus: BTreeMap<usize, bool>,
}

impl SavedState {
    pub fn remember(&mut self, path: impl AsRef<Path>, value: Option<String>) {
        if let Some(v) = value {
            // Never overwrite: the first capture is the pre-run truth. A step
            // re-run before a restore must not record its own output.
            self.files.entry(path.as_ref().display().to_string()).or_insert(v);
        }
    }

    pub fn remember_cpu(&mut self, cpu: usize, online: Option<bool>) {
        if let Some(v) = online {
            self.cpus.entry(cpu).or_insert(v);
        }
    }

    pub fn is_empty(&self) -> bool {
        self.files.is_empty() && self.cpus.is_empty()
    }
}

/// Its name in the database.
pub(crate) const STATE_NAME: &str = "battery_saved_state";

/// A reboot puts every one of these settings back by itself, so values saved
/// before it are stale and must not be written again.
pub(crate) fn is_from_this_boot(saved_at: SystemTime, booted_at: SystemTime) -> bool {
    saved_at >= booted_at
}

/// When this boot started; `None` if the kernel does not say.
pub(crate) fn booted_at() -> Option<SystemTime> {
    let stat = std::fs::read_to_string("/proc/stat").ok()?;
    let line = stat.lines().find_map(|line| line.strip_prefix("btime "))?;
    let seconds = line.trim().parse().ok()?;
    Some(UNIX_EPOCH + Duration::from_secs(seconds))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_saved_before_a_reboot_are_dropped() {
        let booted = booted_at().expect("this is Linux");
        assert!(!is_from_this_boot(booted - Duration::from_secs(1), booted));
        assert!(is_from_this_boot(booted + Duration::from_secs(1), booted));
    }
}
