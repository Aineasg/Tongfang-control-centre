//! Current power readings. Nothing here writes.


use crate::nvidia::{NvidiaState, read_nvidia};
use crate::sysfs;
use crate::topology;

// ═══════════════════════════════════════════════════════════════════════════
// Live readings
// ═══════════════════════════════════════════════════════════════════════════

/// A snapshot of the knobs this crate touches, for display without applying
/// anything. Cheap enough to poll.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct BatteryStatus {
    pub on_ac: Option<bool>,
    pub charge_percent: Option<u64>,
    pub online_cpus: usize,
    pub total_cpus: usize,
    pub epp: Option<String>,
    pub turbo_disabled: Option<bool>,
    pub max_freq_khz: Option<u64>,
    pub pl1_watts: Option<f64>,
    pub aspm: Option<String>,
    /// Package power drawn over the sample window, in watts.
    pub package_watts: Option<f64>,
    /// Whole-system draw from the battery gauge, in watts. `None` on AC.
    pub system_watts: Option<f64>,
    pub nvidia: Option<NvidiaState>,
}

/// Find the AC/mains power_supply node and read its `online` value.
///
/// Naming isn't standardized across boards — this machine's is `AC0`, not
/// `AC` or `ACAD`. Scanning by prefix (mirroring `ec_hal::read_ac_status_sysfs`
/// exactly, so the two don't quietly disagree) is what actually works instead
/// of a hardcoded guess. Verified against real hardware 2026-07-22: a
/// hardcoded `AC`/`ACAD` check read `None` here despite being on AC power.
pub(crate) fn find_ac_online() -> Option<bool> {
    let entries = std::fs::read_dir("/sys/class/power_supply").ok()?;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if (name.starts_with("AC") || name.starts_with("ADP"))
            && let Some(v) = sysfs::read_u64(entry.path().join("online")) {
                return Some(v == 1);
            }
    }
    None
}

/// False when the power source cannot be told.
pub(crate) fn on_battery() -> bool {
    find_ac_online() == Some(false)
}

pub fn read_status() -> BatteryStatus {
    let total = topology::num_cpus();
    let online = (0..total).filter(|&c| topology::is_online(c) == Some(true)).count();

    BatteryStatus {
        on_ac: find_ac_online(),
        charge_percent: sysfs::read_u64("/sys/class/power_supply/BAT0/capacity"),
        online_cpus: online,
        total_cpus: total,
        epp: sysfs::read_str("/sys/devices/system/cpu/cpufreq/policy0/energy_performance_preference"),
        turbo_disabled: sysfs::read_u64("/sys/devices/system/cpu/intel_pstate/no_turbo").map(|v| v == 1),
        max_freq_khz: sysfs::read_u64("/sys/devices/system/cpu/cpufreq/policy0/scaling_max_freq"),
        pl1_watts: sysfs::read_u64("/sys/class/powercap/intel-rapl/intel-rapl:0/constraint_0_power_limit_uw")
            .map(|uw| uw as f64 / 1_000_000.0),
        aspm: sysfs::read_str("/sys/module/pcie_aspm/parameters/policy"),
        package_watts: None,
        system_watts: None,
        nvidia: read_nvidia(),
    }
}

/// Sample CPU package power by differencing the RAPL energy counter.
///
/// **Blocks for `window`** — call it from the worker thread, never the UI
/// thread. Returns `None` if the counter is unreadable or wrapped.
pub fn sample_package_watts(window: std::time::Duration) -> Option<f64> {
    pub(crate) const ENERGY: &str = "/sys/class/powercap/intel-rapl/intel-rapl:0/energy_uj";
    let start = sysfs::read_u64(ENERGY)?;
    std::thread::sleep(window);
    let end = sysfs::read_u64(ENERGY)?;
    let delta = end.checked_sub(start)?; // counter wrapped — skip this sample
    Some(delta as f64 / 1_000_000.0 / window.as_secs_f64())
}

/// Whole-system draw from the battery gauge. `None` while on AC, since
/// `current_now` reads zero (or reverses) when charging.
pub fn sample_system_watts() -> Option<f64> {
    let current_ua = sysfs::read_u64("/sys/class/power_supply/BAT0/current_now")?;
    let voltage_uv = sysfs::read_u64("/sys/class/power_supply/BAT0/voltage_now")?;
    if current_ua == 0 {
        return None;
    }
    Some((current_ua as f64 * voltage_uv as f64) / 1e12)
}
