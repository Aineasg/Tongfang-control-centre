//! What one optimization run changes.

use serde::{Deserialize, Serialize};

use crate::Allowed;

// ═══════════════════════════════════════════════════════════════════════════
// Configuration
// ═══════════════════════════════════════════════════════════════════════════

/// Tunables for one optimization run. The default is the Aggressive preset, for
/// the longest time unplugged.
#[derive(Debug, PartialEq, Clone, Serialize, Deserialize)]
pub struct Config {
    pub epp: bool,
    pub epp_value: String,
    pub disable_turbo: bool,
    pub cap_freq: bool,
    pub max_freq_khz: u64,
    pub offline_p_cores: bool,
    pub limit_e_cores: bool,
    /// How many of the 16 E-cores stay online.
    pub e_cores_kept: usize,
    pub migrate_irqs: bool,
    /// Substrings matched against `/proc/interrupts` lines.
    pub irq_patterns: Vec<String>,
    pub cap_pl1: bool,
    pub pl1_watts: u32,
    pub pcie_aspm: bool,
    pub aspm_policy: String,
    pub pcie_runtime_pm: bool,
    pub nvme_runtime_pm: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            epp: true,
            epp_value: "power".into(),
            disable_turbo: true,
            cap_freq: true,
            max_freq_khz: 1_200_000,
            offline_p_cores: true,
            limit_e_cores: true,
            e_cores_kept: 4,
            migrate_irqs: true,
            irq_patterns: ["i915", "iwlwifi", "nvme", "snd", "enp"].map(String::from).to_vec(),
            cap_pl1: true,
            pl1_watts: 15,
            pcie_aspm: true,
            aspm_policy: "powersupersave".into(),
            pcie_runtime_pm: true,
            nvme_runtime_pm: true,
        }
    }
}

impl Config {
    /// A mild preset that stays comfortable to use: no cores off, no frequency cap.
    pub fn conservative() -> Self {
        Self {
            offline_p_cores: false,
            limit_e_cores: false,
            cap_freq: false,
            migrate_irqs: false,
            pl1_watts: 45,
            ..Self::default()
        }
    }

    /// The same choices with every setting this user may not write turned off,
    /// so a run never reports refusals for greyed-out boxes.
    pub fn without_locked(&self, allowed: &Allowed) -> Self {
        Self {
            epp: self.epp && allowed.epp,
            disable_turbo: self.disable_turbo && allowed.turbo,
            cap_freq: self.cap_freq && allowed.frequency,
            offline_p_cores: self.offline_p_cores && allowed.cores,
            limit_e_cores: self.limit_e_cores && allowed.cores,
            migrate_irqs: self.migrate_irqs && allowed.interrupts,
            cap_pl1: self.cap_pl1 && allowed.power_limit,
            pcie_aspm: self.pcie_aspm && allowed.aspm,
            pcie_runtime_pm: self.pcie_runtime_pm && allowed.pcie_sleep,
            nvme_runtime_pm: self.nvme_runtime_pm && allowed.nvme_sleep,
            ..self.clone()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_locked_setting_is_left_out_of_the_run() {
        let allowed = Allowed { turbo: false, ..Allowed::everything() };
        let run = Config::default().without_locked(&allowed);
        assert!(!run.disable_turbo && run.cap_freq);
    }
}
