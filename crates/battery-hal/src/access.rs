//! Which settings this user may write. Opening for writing changes nothing.

use std::fs::OpenOptions;

use crate::sysfs;

#[derive(Debug, Clone, PartialEq)]
pub struct Allowed {
    pub epp: bool,
    pub turbo: bool,
    pub frequency: bool,
    pub cores: bool,
    pub interrupts: bool,
    pub power_limit: bool,
    pub aspm: bool,
    pub pcie_sleep: bool,
    pub nvme_sleep: bool,
}

/// One file stands for each group: the permissions service sets a group at once.
fn can_write(pattern: &str) -> bool {
    sysfs::glob(pattern).first().is_some_and(|path| OpenOptions::new().write(true).open(path).is_ok())
}

impl Allowed {
    pub fn everything() -> Self {
        Self {
            epp: true,
            turbo: true,
            frequency: true,
            cores: true,
            interrupts: true,
            power_limit: true,
            aspm: true,
            pcie_sleep: true,
            nvme_sleep: true,
        }
    }

    pub fn detect() -> Self {
        Self {
            epp: can_write("/sys/devices/system/cpu/cpufreq/policy0/energy_performance_preference"),
            turbo: can_write("/sys/devices/system/cpu/intel_pstate/no_turbo"),
            frequency: can_write("/sys/devices/system/cpu/cpufreq/policy0/scaling_max_freq"),
            cores: can_write("/sys/devices/system/cpu/cpu1/online"),
            interrupts: can_write("/proc/irq/1/smp_affinity_list"),
            power_limit: can_write("/sys/class/powercap/intel-rapl/intel-rapl:0/constraint_0_power_limit_uw"),
            aspm: can_write("/sys/module/pcie_aspm/parameters/policy"),
            pcie_sleep: can_write("/sys/bus/pci/devices/0000:00:00.0/power/control"),
            nvme_sleep: can_write("/sys/class/nvme/nvme*/device/power/control"),
        }
    }

    pub fn all(&self) -> bool {
        *self == Self::everything()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_read_only_file_is_not_writable() {
        assert!(!can_write("/proc/version"));
        assert!(!can_write("/no/such/file"));
    }
}
