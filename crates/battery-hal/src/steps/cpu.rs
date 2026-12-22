//! Steps that change the processor.

use std::path::{Path, PathBuf};

use super::{change, summarize};
use crate::originals::{frequency_to_restore, preference_to_restore};
use crate::readings::on_battery;
use crate::sysfs::{self, WriteOutcome};
use crate::topology::{self, Topology};
use crate::{SavedState, StepResult, StepStatus};

pub(crate) const CPU_ROOT: &str = "/sys/devices/system/cpu";
pub(crate) const RAPL_PL1: &str = "/sys/class/powercap/intel-rapl/intel-rapl:0/constraint_0_power_limit_uw";

// ── 2. Energy Performance Preference ──────────────────────────────────────

/// The per-core files of the cores that are on; an off core refuses them.
fn online_policies(file: &str) -> Vec<PathBuf> {
    let mut paths = sysfs::glob(&format!("{CPU_ROOT}/cpufreq/policy*/{file}"));
    paths.retain(|path| sysfs::read_str(path).is_some_and(|value| !value.is_empty()));
    paths
}

pub fn set_epp(value: &str, saved: &mut SavedState) -> StepResult {
    let paths = online_policies("energy_performance_preference");
    let unplugged = on_battery();
    let outcomes = paths
        .iter()
        .map(|p| {
            let before = sysfs::read_str(p).map(|now| preference_to_restore(now, unplugged));
            change(p, before, value, saved)
        })
        .collect::<Vec<_>>();
    summarize("EPP → power", &outcomes, "policy domains")
}

// ── 3. Turbo boost ────────────────────────────────────────────────────────

pub fn disable_turbo(saved: &mut SavedState) -> StepResult {
    pub(crate) const NAME: &str = "Turbo boost off";
    let no_turbo = format!("{CPU_ROOT}/intel_pstate/no_turbo");
    if std::path::Path::new(&no_turbo).exists() {
        let before = sysfs::read_str(&no_turbo);
        return match change(Path::new(&no_turbo), before, "1", saved) {
            WriteOutcome::Applied => StepResult::ok(NAME, "intel_pstate/no_turbo = 1"),
            WriteOutcome::Denied => StepResult::denied(NAME, "permission denied"),
            _ => StepResult::failed(NAME, "write rejected"),
        };
    }

    // Fallback for non-intel_pstate systems: per-policy boost knobs.
    let paths = sysfs::glob(&format!("{CPU_ROOT}/cpufreq/policy*/boost"));
    let outcomes = paths
        .iter()
        .map(|p| {
            change(p, sysfs::read_str(p), "0", saved)
        })
        .collect::<Vec<_>>();
    summarize(NAME, &outcomes, "policy domains")
}

// ── 4. Max frequency cap ──────────────────────────────────────────────────

pub fn cap_max_freq(khz: u64, saved: &mut SavedState) -> StepResult {
    let paths = online_policies("scaling_max_freq");
    let unplugged = on_battery();
    let outcomes = paths
        .iter()
        .map(|p| {
            let hardware = sysfs::read_str(p.with_file_name("cpuinfo_max_freq"));
            let before = sysfs::read_str(p).map(|now| frequency_to_restore(now, hardware, unplugged));
            change(p, before, &khz.to_string(), saved)
        })
        .collect::<Vec<_>>();
    let mut r = summarize("Max frequency cap", &outcomes, "policy domains");
    if r.status == StepStatus::Ok {
        r.detail = format!("{:.1} GHz on {}", khz as f64 / 1_000_000.0, r.detail);
    }
    r
}

// ── 5/6. Core offlining ───────────────────────────────────────────────────

/// Like `change`, for a CPU's on/off switch. A CPU that was already as wanted
/// is not remembered: whoever switched it (the unplug service) switches it back,
/// and Restore must not undo that.
fn change_cpu(cpu: usize, online: bool, saved: &mut SavedState) -> WriteOutcome {
    let before = topology::is_online(cpu);
    let outcome = topology::set_online(cpu, online);
    if outcome == WriteOutcome::Applied && before != Some(online) {
        saved.remember_cpu(cpu, before);
    }
    outcome
}

/// Offline every P-core thread except the BSP (CPU 0), which cannot be
/// offlined at all.
pub fn offline_p_cores(topo: &Topology, saved: &mut SavedState) -> StepResult {
    pub(crate) const NAME: &str = "P-cores offline";
    if !topo.is_hybrid() {
        return StepResult::skipped(NAME, "non-hybrid CPU — refusing to offline cores");
    }
    let targets: Vec<_> = topo.p_cores.iter().copied().filter(|&c| c != topology::BSP).collect();
    let outcomes = targets
        .iter()
        .map(|&cpu| {
            change_cpu(cpu, false, saved)
        })
        .collect::<Vec<_>>();

    let mut r = summarize(NAME, &outcomes, "threads");
    if r.status == StepStatus::Ok {
        r.detail = format!("{} (CPU 0 stays — BSP)", r.detail);
    }
    r
}

/// Keep `keep` E-cores online and offline the rest.
pub fn limit_e_cores(topo: &Topology, keep: usize, saved: &mut SavedState) -> StepResult {
    pub(crate) const NAME: &str = "E-cores limited";
    if !topo.is_hybrid() {
        return StepResult::skipped(NAME, "non-hybrid CPU");
    }
    let outcomes = topo
        .e_cores
        .iter()
        .enumerate()
        .map(|(i, &cpu)| {
            change_cpu(cpu, i < keep, saved)
        })
        .collect::<Vec<_>>();

    let mut r = summarize(NAME, &outcomes, "E-cores");
    if r.status == StepStatus::Ok {
        let kept = keep.min(topo.e_cores.len());
        r.detail = format!("{kept} online, {} offline", topo.e_cores.len().saturating_sub(kept));
    }
    r
}

// ── 7. IRQ affinity ───────────────────────────────────────────────────────

/// Pin device IRQs to the E-cores that remain online, so the P-cores can
/// reach deeper C-states instead of being woken for every interrupt.
///
/// Previous affinities are recorded into [`SavedState`] like every other
/// step, so `restore()` un-pins them again.
pub fn migrate_irqs(topo: &Topology, keep: usize, patterns: &[String], saved: &mut SavedState) -> StepResult {
    pub(crate) const NAME: &str = "IRQs → E-cores";
    if !topo.is_hybrid() || topo.e_cores.is_empty() {
        return StepResult::skipped(NAME, "no E-cores to migrate to");
    }
    let Some(interrupts) = sysfs::read_str("/proc/interrupts") else {
        return StepResult::skipped(NAME, "/proc/interrupts unreadable");
    };

    let online: Vec<usize> = topo.e_cores.iter().copied().take(keep).collect();
    if online.is_empty() {
        return StepResult::skipped(NAME, "no E-cores left online");
    }
    // Explicit comma list rather than "first-last": the kept E-cores are
    // ascending but nothing guarantees their CPU numbers are contiguous.
    let affinity = online.iter().map(usize::to_string).collect::<Vec<_>>().join(",");

    let mut outcomes = Vec::new();
    for line in interrupts.lines() {
        if !patterns.iter().any(|p| line.contains(p.as_str())) {
            continue;
        }
        let Some((num, _)) = line.trim_start().split_once(':') else { continue };
        let Ok(irq) = num.trim().parse::<u32>() else { continue };
        let path = format!("/proc/irq/{irq}/smp_affinity_list");
        if std::path::Path::new(&path).exists() {
            let before = sysfs::read_str(&path);
            outcomes.push(change(Path::new(&path), before, &affinity, saved));
        }
    }

    let mut r = summarize(NAME, &outcomes, "IRQs");
    if r.status == StepStatus::Ok {
        r.detail = format!("{} pinned to CPUs {affinity}", r.detail);
    }
    r
}

// ── 8. RAPL PL1 ───────────────────────────────────────────────────────────

pub fn cap_pl1(watts: u32, saved: &mut SavedState) -> StepResult {
    pub(crate) const NAME: &str = "PL1 cap";
    if !std::path::Path::new(RAPL_PL1).exists() {
        return StepResult::skipped(NAME, "intel-rapl constraint not present");
    }
    let before = sysfs::read_str(RAPL_PL1);
    let limit = (watts as u64 * 1_000_000).to_string();
    match change(Path::new(RAPL_PL1), before, &limit, saved) {
        WriteOutcome::Applied => StepResult::ok(NAME, format!("{watts} W")),
        WriteOutcome::Denied => StepResult::denied(NAME, "permission denied"),
        _ => StepResult::failed(NAME, "rejected (may be locked by BIOS)"),
    }
}
