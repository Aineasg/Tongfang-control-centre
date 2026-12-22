//! Everything battery mode changes, applied and reverted together.

use std::path::PathBuf;

use crate::sync::cpu::*;
use crate::sync::display::*;
use crate::sync::sysfs_settings::*;

/// Everything battery mode changes, so it can all be reverted together.
///
/// Deliberately untouched, by request: WiFi, Bluetooth and the r8125 NIC.
/// Also checked and left as-is: USB autosuspend and NVMe APST were already
/// at sane defaults.
pub(crate) struct BatteryState {
    pub(crate) cpu_freqs: Vec<(PathBuf, u64)>,
    offlined_cpus: Vec<u32>,
    aspm_policy: String,
    audio_power_save: String,
    edp_monitor: Option<EdpMonitor>,
}

/// Exists while battery mode is applied, so a run that was killed is noticed.
/// The runtime folder empties at reboot, which also resets every setting.
fn marker_path() -> Option<PathBuf> {
    let runtime = std::env::var_os("XDG_RUNTIME_DIR")?;
    Some(PathBuf::from(runtime).join("control-center-battery-mode"))
}

/// What an earlier run left applied; `None` when it restored everything.
pub(crate) fn leftover_from_an_earlier_run() -> Option<BatteryState> {
    if !marker_path()?.exists() {
        return None;
    }
    log::warn!("power: the last run left battery mode applied");
    let offlined_cpus = [BATTERY_OFFLINE_P_CORES, BATTERY_OFFLINE_E_CORES].concat();
    // Restore goes by the hardware maximum, not by the value kept here.
    let cpu_freqs = cpu_scaling_max_paths().into_iter().map(|path| (path, BATTERY_MAX_FREQ_KHZ)).collect();
    Some(BatteryState {
        cpu_freqs,
        offlined_cpus,
        aspm_policy: ASPM_FALLBACK_VALUE.to_string(),
        audio_power_save: AUDIO_FALLBACK_VALUE.to_string(),
        edp_monitor: current_edp_monitor(),
    })
}

pub(crate) fn apply_battery_savings() -> BatteryState {
    if let Some(marker) = marker_path()
        && let Err(e) = std::fs::write(&marker, "")
    {
        log::error!("power: could not note that battery mode is on: {e}");
    }
    // Offline first: an offlined core's `cpufreq` directory disappears,
    // so `apply_cpu_cap` then naturally only caps what's left.
    let mut offlined_cpus = offline_cores(BATTERY_OFFLINE_P_CORES);
    offlined_cpus.extend(offline_cores(BATTERY_OFFLINE_E_CORES));

    let cpu_freqs = apply_cpu_cap();

    let aspm_policy = capture_restore_value(
        current_aspm_policy(),
        ASPM_BATTERY_VALUE,
        ASPM_FALLBACK_VALUE,
        "PCIe ASPM policy",
    );
    if let Err(e) = std::fs::write(ASPM_POLICY_PATH, ASPM_BATTERY_VALUE) {
        log::error!("power: could not set PCIe ASPM to {ASPM_BATTERY_VALUE}: {e}");
    }

    let audio_power_save = capture_restore_value(
        std::fs::read_to_string(AUDIO_POWER_SAVE_PATH).ok().map(|s| s.trim().to_string()),
        AUDIO_BATTERY_VALUE,
        AUDIO_FALLBACK_VALUE,
        "audio codec power_save",
    );
    if let Err(e) = std::fs::write(AUDIO_POWER_SAVE_PATH, AUDIO_BATTERY_VALUE) {
        log::error!("power: could not set audio codec power_save: {e}");
    }

    let edp_monitor = current_edp_monitor();
    if let Some(mon) = &edp_monitor {
        set_edp_refresh(mon, BATTERY_REFRESH_HZ);
    } else {
        log::warn!("power: could not find an eDP monitor via hyprctl, leaving refresh rate alone");
    }

    log::info!(
        "power: on battery — offlined {} core(s), capped remaining {} to {:.1}GHz, PCIe \
         ASPM -> powersave, audio codec idle timeout -> 1s, panel refresh -> {}Hz",
        offlined_cpus.len(),
        cpu_freqs.len(),
        BATTERY_MAX_FREQ_KHZ as f64 / 1_000_000.0,
        BATTERY_REFRESH_HZ
    );

    BatteryState { cpu_freqs, offlined_cpus, aspm_policy, audio_power_save, edp_monitor }
}

pub(crate) fn restore_battery_savings(state: &BatteryState) {
    // Topology first, then settings — mirrors `apply_battery_savings`.
    online_cores(&state.offlined_cpus);
    restore_cpu_freqs(&state.cpu_freqs);

    if let Err(e) = std::fs::write(ASPM_POLICY_PATH, &state.aspm_policy) {
        log::error!("power: could not restore PCIe ASPM policy: {e}");
    }
    if let Err(e) = std::fs::write(AUDIO_POWER_SAVE_PATH, &state.audio_power_save) {
        log::error!("power: could not restore audio codec power_save: {e}");
    }
    if let Some(mon) = &state.edp_monitor {
        set_edp_refresh(mon, &mon.restore_refresh);
    }

    if let Some(marker) = marker_path() {
        // Absent when it could not be written; nothing to do then.
        let _ = std::fs::remove_file(marker);
    }

    log::info!(
        "power: AC restored — brought {} core(s) back online, reverted the freq cap on \
         {} more, and restored ASPM/audio/panel refresh",
        state.offlined_cpus.len(),
        state.cpu_freqs.len()
    );
}
