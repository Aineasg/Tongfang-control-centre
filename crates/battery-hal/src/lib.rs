//! On-demand battery power optimization.
//!
//! A port of my `battery_optimize.fish` into a library the control
//! centre can call from a button, deliberately **without** the parts that made
//! it a boot-time oneshot: no systemd unit, no polkit rule, no KDE power hook,
//! no `notify-send`. You run it when you want it.
//!
//! ## Two things this adds over the shell script
//!
//! 1. **Restore.** The script relied on a reboot to undo itself — reasonable
//!    for something triggered on AC-unplug, unacceptable for a button in an
//!    app you leave running. Every step records the previous value into
//!    [`SavedState`], which is persisted to disk so a restore still works
//!    after the app restarts.
//!
//! 2. **Runtime P/E-core detection** instead of hardcoded CPU indices — see
//!    [`topology`].
//!
//! ## Privileges
//!
//! Almost every write here needs root. Run unprivileged, the steps report
//! [`StepStatus::Denied`] individually rather than failing as a batch, so the
//! UI can show exactly what would need elevation. See [`Report::needs_root`].

mod access;
mod config;
mod nvidia;
mod originals;
mod readings;
mod report;
mod saved_state;
pub use access::Allowed;
pub use config::Config;
pub use nvidia::NvidiaState;
pub use readings::{BatteryStatus, read_status, sample_package_watts, sample_system_watts};
pub use report::{Report, StepResult, StepStatus};
pub use saved_state::SavedState;
pub mod steps;
pub mod sysfs;
pub mod topology;


use saved_state::{STATE_NAME, booted_at, is_from_this_boot};
use store::Db;
use topology::Topology;

// ═══════════════════════════════════════════════════════════════════════════
// Orchestration
// ═══════════════════════════════════════════════════════════════════════════

pub struct BatteryOptimizer {
    topo: Topology,
    saved: SavedState,
}

impl Default for BatteryOptimizer {
    fn default() -> Self {
        Self::new()
    }
}

impl BatteryOptimizer {
    pub fn new() -> Self {
        Self { topo: Topology::detect(), saved: Self::load_state().unwrap_or_default() }
    }

    pub fn topology(&self) -> &Topology {
        &self.topo
    }

    /// True if a previous run left changes that have not been restored.
    pub fn is_applied(&self) -> bool {
        !self.saved.is_empty()
    }

    /// Run the configured steps in the script's original order.
    pub fn apply(&mut self, cfg: &Config) -> Report {
        let mut steps = Vec::new();

        if cfg.epp {
            steps.push(steps::set_epp(&cfg.epp_value, &mut self.saved));
        }
        if cfg.disable_turbo {
            steps.push(steps::disable_turbo(&mut self.saved));
        }
        if cfg.offline_p_cores {
            steps.push(steps::offline_p_cores(&self.topo, &mut self.saved));
        }
        if cfg.limit_e_cores {
            steps.push(steps::limit_e_cores(&self.topo, cfg.e_cores_kept, &mut self.saved));
        }
        // After the cores: a core brought online later would miss the cap.
        if cfg.cap_freq {
            steps.push(steps::cap_max_freq(cfg.max_freq_khz, &mut self.saved));
        }
        if cfg.migrate_irqs {
            steps.push(steps::migrate_irqs(&self.topo, cfg.e_cores_kept, &cfg.irq_patterns, &mut self.saved));
        }
        if cfg.cap_pl1 {
            steps.push(steps::cap_pl1(cfg.pl1_watts, &mut self.saved));
        }
        if cfg.pcie_aspm {
            steps.push(steps::pcie_aspm(&cfg.aspm_policy, &mut self.saved));
        }
        if cfg.pcie_runtime_pm {
            steps.push(steps::pcie_runtime_pm(&mut self.saved));
        }
        if cfg.nvme_runtime_pm {
            steps.push(steps::nvme_runtime_pm(&mut self.saved));
        }

        self.persist_state();
        Report { steps }
    }

    /// Put back everything [`apply`](Self::apply) changed.
    ///
    /// CPUs are brought back online *before* per-policy files are rewritten:
    /// an offline CPU's `cpufreq` directory disappears, so restoring frequency
    /// caps first would silently skip every core that is currently down.
    pub fn restore(&mut self) -> Report {
        let mut steps = Vec::new();

        let cpu_outcomes: Vec<_> = self
            .saved
            .cpus
            .iter()
            .map(|(&cpu, &was_online)| topology::set_online(cpu, was_online))
            .collect();
        let cpu_denied = cpu_outcomes.iter().filter(|o| **o == sysfs::WriteOutcome::Denied).count();
        let cpu_failed = cpu_outcomes.iter().filter(|o| **o == sysfs::WriteOutcome::Failed).count();
        if !cpu_outcomes.is_empty() {
            let restored = cpu_outcomes.iter().filter(|o| **o == sysfs::WriteOutcome::Applied).count();
            steps.push(if cpu_denied > 0 && restored == 0 {
                StepResult::denied("CPUs restored", "permission denied")
            } else if cpu_failed > 0 && restored == 0 {
                StepResult::failed("CPUs restored", format!("{cpu_failed} threads refused"))
            } else {
                StepResult::ok("CPUs restored", format!("{restored} threads"))
            });
        }

        let mut restored = 0usize;
        let mut denied = 0usize;
        let mut failed = 0usize;
        for (path, value) in &self.saved.files {
            match sysfs::write_str(path, value) {
                sysfs::WriteOutcome::Applied => restored += 1,
                sysfs::WriteOutcome::Denied => denied += 1,
                sysfs::WriteOutcome::Failed => failed += 1,
                // Absent: the knob disappeared (device gone) — nothing to
                // put back, and nothing worth keeping the state alive for.
                sysfs::WriteOutcome::Absent => {}
            }
        }
        if restored + denied + failed > 0 {
            steps.push(if denied > 0 && restored == 0 {
                StepResult::denied("Settings restored", "permission denied")
            } else if failed > 0 && restored == 0 {
                StepResult::failed("Settings restored", format!("{failed} values refused"))
            } else {
                let mut detail = format!("{restored} values");
                if denied + failed > 0 {
                    detail.push_str(&format!(" ({denied} denied, {failed} failed)"));
                }
                StepResult::ok("Settings restored", detail)
            });
        }

        // Only forget the saved state if we actually managed to put it all
        // back (CPU onlining included); a denied or failed restore must keep
        // the ability to retry.
        if denied == 0 && failed == 0 && cpu_denied == 0 && cpu_failed == 0 {
            self.saved = SavedState::default();
            if let Err(e) = Db::standard().remove(STATE_NAME) {
                log::warn!("could not forget the battery saved-state: {e}");
            }
        }

        if steps.is_empty() {
            steps.push(StepResult::skipped("Restore", "nothing to undo"));
        }
        Report { steps }
    }

    fn persist_state(&self) {
        match serde_json::to_string_pretty(&self.saved) {
            Ok(json) => {
                // Dated: values saved before the last boot are ignored.
                if let Err(e) = Db::standard().write_dated(STATE_NAME, &json) {
                    log::warn!("could not persist battery saved-state: {e}");
                }
            }
            Err(e) => log::warn!("could not serialize battery saved-state: {e}"),
        }
    }

    fn load_state() -> Option<SavedState> {
        let db = Db::standard();
        let saved_at = db.saved_at(STATE_NAME).ok()??;
        if booted_at().is_some_and(|booted| !is_from_this_boot(saved_at, booted)) {
            return None;
        }
        serde_json::from_str(&db.read(STATE_NAME).ok()??).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_state_keeps_first_capture() {
        let mut s = SavedState::default();
        s.remember("/x", Some("original".into()));
        s.remember("/x", Some("later".into()));
        assert_eq!(s.files["/x"], "original");
    }

    #[test]
    fn conservative_preset_leaves_cores_alone() {
        let c = Config::conservative();
        assert!(!c.offline_p_cores && !c.limit_e_cores && !c.cap_freq);
    }

    #[test]
    fn report_flags_root_requirement() {
        let r = Report { steps: vec![StepResult::denied("x", "nope")] };
        assert!(r.needs_root());
    }
}
