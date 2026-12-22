//! Battery mode's frequency cap and core offlining.

use std::path::PathBuf;

pub(crate) use app_config::battery::{
    AUTO_MAX_FREQ_KHZ as BATTERY_MAX_FREQ_KHZ, AUTO_OFFLINE_E_CORES as BATTERY_OFFLINE_E_CORES,
    AUTO_OFFLINE_P_CORES as BATTERY_OFFLINE_P_CORES,
};

/// Discovered fresh each call, since battery mode changes which CPUs are
/// online. Never runs in the poll path, so the `read_dir` is free.
pub(crate) fn cpu_scaling_max_paths() -> Vec<PathBuf> {
    let mut paths = Vec::new();
    let Ok(entries) = std::fs::read_dir("/sys/devices/system/cpu") else {
        return paths;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        // "cpu0", "cpu1", ... not "cpufreq"/"cpuidle", which sit here too.
        if !name.starts_with("cpu") || !name["cpu".len()..].bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        // Check `online` rather than racing `cpufreq`'s directory
        // teardown, which briefly still exists after offlining. cpu0 has
        // no `online` file, so absent means online.
        let online_path = entry.path().join("online");
        let is_online = std::fs::read_to_string(&online_path).map(|s| s.trim() == "1").unwrap_or(true);
        if !is_online {
            continue;
        }
        let path = entry.path().join("cpufreq/scaling_max_freq");
        if path.exists() {
            paths.push(path);
        }
    }
    paths
}

fn read_khz(path: &PathBuf) -> Option<u64> {
    std::fs::read_to_string(path).ok()?.trim().parse().ok()
}

/// Best-effort per core: one stuck core shouldn't leave the rest uncapped.
pub(crate) fn apply_cpu_cap() -> Vec<(PathBuf, u64)> {
    let mut saved = Vec::new();
    for path in cpu_scaling_max_paths() {
        let Some(original) = read_khz(&path) else {
            log::error!("power: could not read {}", path.display());
            continue;
        };
        match std::fs::write(&path, BATTERY_MAX_FREQ_KHZ.to_string()) {
            Ok(()) => saved.push((path, original)),
            Err(e) => log::error!(
                "power: could not write {} (needs \
                 control-center-hw-perms.service — see system/README.md): {e}",
                path.display()
            ),
        }
    }
    saved
}

/// Only a higher cap, or one that cannot be read, is put back: a lower one was
/// asked for (the Battery saver) and saves more.
fn has_drifted(current: Option<u64>) -> bool {
    current.is_none_or(|khz| khz > BATTERY_MAX_FREQ_KHZ)
}

/// Battery-side counterpart to the reconciliation pass.
pub(crate) fn reassert_cpu_cap(capped: &[(PathBuf, u64)]) {
    for (path, _original) in capped {
        if has_drifted(read_khz(path)) {
            log::warn!(
                "power: {} drifted from the battery cap — reapplying",
                path.display()
            );
            if let Err(e) = std::fs::write(path, BATTERY_MAX_FREQ_KHZ.to_string()) {
                log::error!("power: could not reapply cap to {}: {e}", path.display());
            }
        }
    }
}

pub(crate) fn restore_cpu_freqs(saved: &[(PathBuf, u64)]) {
    for (path, original) in saved {
        // `original` is only right if it was uncapped when read; one
        // incomplete restore poisons every later cycle. `cpuinfo_max_freq`
        // can't be.
        let max_path = path.with_file_name("cpuinfo_max_freq");
        let target = read_khz(&max_path).unwrap_or(*original);
        if let Err(e) = std::fs::write(path, target.to_string()) {
            log::error!("power: could not restore {}: {e}", path.display());
            continue;
        }
        if read_khz(path) != Some(target) {
            log::warn!(
                "power: wrote {target} to {} to restore it, but the read-back doesn't match",
                path.display()
            );
        }
    }
}

fn cpu_online_path(cpu: u32) -> PathBuf {
    PathBuf::from(format!("/sys/devices/system/cpu/cpu{cpu}/online"))
}

/// Returns only the CPUs actually taken offline, so restore can't try to
/// re-enable one that never went down.
pub(crate) fn offline_cores(cpus: &[u32]) -> Vec<u32> {
    let mut offlined = Vec::new();
    for &cpu in cpus {
        match std::fs::write(cpu_online_path(cpu), "0") {
            Ok(()) => offlined.push(cpu),
            Err(e) => log::error!(
                "power: could not offline cpu{cpu} (needs control-center-hw-perms.service \
                 to cover cpu*/online — see system/README.md): {e}"
            ),
        }
    }
    offlined
}

/// Brings CPUs back online and re-asserts their hardware max — the kernel
/// normally resets the policy on hotplug, but don't assume it.
pub(crate) fn online_cores(cpus: &[u32]) {
    for &cpu in cpus {
        let online_path = cpu_online_path(cpu);
        if let Err(e) = std::fs::write(&online_path, "1") {
            log::error!("power: could not bring cpu{cpu} back online: {e}");
            continue;
        }
        let max_path = PathBuf::from(format!("/sys/devices/system/cpu/cpu{cpu}/cpufreq/cpuinfo_max_freq"));
        let scaling_path = PathBuf::from(format!("/sys/devices/system/cpu/cpu{cpu}/cpufreq/scaling_max_freq"));
        if let Some(max) = read_khz(&max_path)
            && let Err(e) = std::fs::write(&scaling_path, max.to_string()) {
                log::error!("power: could not uncap cpu{cpu} after bringing it back online: {e}");
            }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lower_cap_chosen_by_the_owner_is_left_alone() {
        assert!(!has_drifted(Some(1_200_000)));
        assert!(!has_drifted(Some(BATTERY_MAX_FREQ_KHZ)));
        assert!(has_drifted(Some(5_000_000)));
        assert!(has_drifted(None));
    }
}

