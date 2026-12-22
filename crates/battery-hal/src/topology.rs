//! Runtime P-core / E-core discovery for the hybrid i9-14900HX.
//!
//! The original `battery_optimize.fish` hardcoded "CPUs 0-15 are P-cores,
//! 16-31 are E-cores". That is correct on this machine today, but it is an
//! assumption about enumeration order rather than a fact read from the kernel,
//! and offlining the wrong 15 CPUs is not a mistake worth risking. So we
//! derive it instead.
//!
//! Method: the kernel lists the two core types of a hybrid Intel processor in
//! `/sys/devices/cpu_core/cpus` and `/sys/devices/cpu_atom/cpus`. Maximum clock
//! speed is not used: favoured cores make a non-hybrid processor look hybrid.

use crate::sysfs;

const CPU_ROOT: &str = "/sys/devices/system/cpu";
const PERFORMANCE_CPUS: &str = "/sys/devices/cpu_core/cpus";
const EFFICIENCY_CPUS: &str = "/sys/devices/cpu_atom/cpus";

#[derive(Debug, Clone, Default)]
pub struct Topology {
    /// Logical CPUs belonging to performance cores, ascending.
    pub p_cores: Vec<usize>,
    /// Logical CPUs belonging to efficiency cores, ascending.
    pub e_cores: Vec<usize>,
}

impl Topology {
    /// Probe the running system. Without both core lists every CPU counts as a
    /// P-core, so the steps that switch cores off skip themselves.
    pub fn detect() -> Self {
        let performance = sysfs::read_str(PERFORMANCE_CPUS);
        let efficiency = sysfs::read_str(EFFICIENCY_CPUS);
        match (performance, efficiency) {
            (Some(performance), Some(efficiency)) => {
                Self { p_cores: cpu_list(&performance), e_cores: cpu_list(&efficiency) }
            }
            _ => Self { p_cores: (0..num_cpus()).collect(), e_cores: Vec::new() },
        }
    }

    pub fn is_hybrid(&self) -> bool {
        !self.p_cores.is_empty() && !self.e_cores.is_empty()
    }

    /// Human-readable one-liner for the UI.
    pub fn summary(&self) -> String {
        if !self.is_hybrid() {
            return format!("{} CPUs (non-hybrid)", self.p_cores.len() + self.e_cores.len());
        }
        format!("{} P-core threads, {} E-cores", self.p_cores.len(), self.e_cores.len())
    }
}

/// The kernel's list form, such as `0-7,16`.
fn cpu_list(text: &str) -> Vec<usize> {
    let mut cpus = Vec::new();
    for part in text.trim().split(',') {
        let (first, last) = part.split_once('-').unwrap_or((part, part));
        if let (Ok(first), Ok(last)) = (first.parse::<usize>(), last.parse::<usize>()) {
            cpus.extend(first..=last);
        }
    }
    cpus
}

/// Count logical CPUs by enumerating `cpu[0-9]*` directories.
pub fn num_cpus() -> usize {
    sysfs::glob(&format!("{CPU_ROOT}/cpu*/uevent")).len().max(1)
}

/// CPU 0 is the Boot Strap Processor — the kernel refuses to offline it, and
/// it has no `online` file at all. Every caller must skip it.
pub const BSP: usize = 0;

/// Read the online state of a logical CPU. `Some(true)` for the BSP, which
/// exposes no `online` file precisely because it can never be offline.
pub fn is_online(cpu: usize) -> Option<bool> {
    if cpu == BSP {
        return Some(true);
    }
    sysfs::read_u64(format!("{CPU_ROOT}/cpu{cpu}/online")).map(|v| v == 1)
}

pub fn set_online(cpu: usize, online: bool) -> sysfs::WriteOutcome {
    if cpu == BSP {
        // Not an error — asking to online the BSP is trivially satisfied, and
        // asking to offline it is a caller bug we absorb rather than propagate.
        return sysfs::WriteOutcome::Absent;
    }
    sysfs::write_str(format!("{CPU_ROOT}/cpu{cpu}/online"), if online { "1" } else { "0" })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_kernels_cpu_lists() {
        assert_eq!(cpu_list("0-3,8\n"), vec![0, 1, 2, 3, 8]);
        assert!(cpu_list("").is_empty());
    }
}
