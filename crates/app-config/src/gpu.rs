//! GPU overclocking through the LACT service: where it listens, and the limits.

pub const LACT_SOCKET: &str = "/run/lactd.sock";
/// The NVIDIA card's LACT id starts with its PCI vendor number.
pub const NVIDIA_ID_PREFIX: &str = "10DE:";
/// How long new offsets must run before they are confirmed. LACT puts the old
/// ones back on its own after `apply_settings_timer` (5 s), so keep this shorter.
pub const CONFIRM_AFTER_MILLISECONDS: u64 = 2000;
pub const REPLY_TIMEOUT_SECONDS: u64 = 5;

/// Slider ends, in LACT's units. The vendor's Windows app used +100 (custom) and
/// +150 (Turbo "OC ON") for the core. LACT's memory number is twice the change
/// in memory clock.
pub const CORE_OFFSET_RANGE: (i32, i32) = (0, 250);
pub const MEMORY_OFFSET_RANGE: (i32, i32) = (0, 2000);
/// The vendor's Turbo "OC ON" core offset.
pub const TURBO_CORE_OFFSET: i32 = 150;
