//! What the automatic battery mode (`control-center daemon`) does when unplugged. Shared
//! so the Battery page can say so without keeping its own copy.

/// 2.1 GHz, in `scaling_max_freq`'s kHz.
pub const AUTO_MAX_FREQ_KHZ: u64 = 2_100_000;

/// P-core threads switched off; cpu0 and cpu1 stay.
pub const AUTO_OFFLINE_P_CORES: &[u32] = &[2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];

/// Upper half of the E-cores (cpu16-31 are E-cores, one thread each).
pub const AUTO_OFFLINE_E_CORES: &[u32] = &[24, 25, 26, 27, 28, 29, 30, 31];

/// The ASPM policy set when unplugged, and the one to go back to.
pub const AUTO_ASPM_POLICY: &str = "powersave";
pub const NORMAL_ASPM_POLICY: &str = "default";

/// The energy preference behind the "power-saver" profile, and the balanced one.
pub const AUTO_PREFERENCE: &str = "power";
pub const NORMAL_PREFERENCE: &str = "balance_performance";
