//! Embedded-controller (EC) addresses and bits for the X6RP57TW.
//!
//! Every write address here was recorded from the vendor's own Control Center
//! service (see `tools/fake-ec`). Do not add an address found by probing.

// ── Mode switching ────────────────────────────────────────────────────────
/// The EC's RAM as physical memory: `INOU`'s resource range in the firmware.
pub const EC_RAM_ADDRESS: u32 = 0xFE41_0000;
pub const EC_RAM_LENGTH: u16 = 0x1000;

/// Bit 0 says "a Control Center is running"; a fan curve does nothing without it.
/// While set, the EC only reports the mode button and leaves switching to software.
pub const APP_PRESENT: u16 = 0x0741;
pub const APP_PRESENT_BIT: u8 = 0x01;
pub const GPU_CONTROL: u16 = 0x0743;
/// 0xA0 office, 0x00 gaming, 0x10 turbo; bit 6 is fan boost.
pub const FAN_MODE: u16 = 0x0751;
pub const FAN_MODE_OFFICE: u8 = 0xA0;
pub const FAN_MODE_TURBO: u8 = 0x10;
pub const FAN_MODE_GAMING: u8 = 0x00;
pub const FAN_MODE_PROFILE_BITS: u8 = 0xB0;
pub const FAN_BOOST_BIT: u8 = 0x40;
/// Custom mode is on when this bit and `CUSTOM_MODE_SECOND` bit 7 are set.
pub const CUSTOM_MODE: u16 = 0x0727;
pub const CUSTOM_MODE_BIT: u8 = 0x40;
pub const CUSTOM_MODE_SECOND: u16 = 0x0726;
pub const CUSTOM_MODE_SECOND_BIT: u8 = 0x80;

// ── Custom-mode power limits, watts (0 = the EC's own default) ────────────
pub const PL1: u16 = 0x0783;
pub const PL2: u16 = 0x0784;
pub const PL4: u16 = 0x0785;

/// Custom mode's CPU temperature limit: `TEMPERATURE_LIMIT_ON` plus the degrees
/// under the CPU's maximum; 0 = no limit of its own.
pub const TEMPERATURE_LIMIT: u16 = 0x0786;
pub const TEMPERATURE_LIMIT_ON: u8 = 0x80;

// ── Battery protection ────────────────────────────────────────────────────
pub const BATTERY_MODE: u16 = 0x07A6;
pub const BATTERY_MODE_BITS: u8 = 0x30;

// ── Fan tables ────────────────────────────────────────────────────────────
pub const KEYBOARD_EVENT: u16 = 0x07AC;
/// "Fan switch speed": `FAN_SWITCH_SPEED_ON` plus milliseconds / 100; 0 = EC's own.
pub const FAN_SWITCH_SPEED: u16 = 0x0787;
pub const FAN_SWITCH_SPEED_ON: u8 = 0x80;
pub const SPLIT_FAN_TABLES: u16 = 0x07C5;
pub const SPLIT_FAN_TABLES_BIT: u8 = 0x80;
pub const FAN_TABLE_CONTROL: u16 = 0x07C6;
/// While set, the EC follows the table at `FAN_TABLE_START`.
pub const FAN_TABLE_ON_BIT: u8 = 0x04;
pub const FAN_TABLE_START: u16 = 0x0F00;
pub const FAN_TABLE_LENGTH: usize = 0x60;

// ── Factory table request (the service's start-up handshake) ──────────────
pub const TABLE_REQUEST_NUMBER: u16 = 0x0F5F;
pub const TABLE_REQUEST_PASSWORD_LOW: u16 = 0x0F5D;
pub const TABLE_REQUEST_PASSWORD_HIGH: u16 = 0x0F5E;
pub const TABLE_REQUEST_PASSWORD: (u8, u8) = (0xFD, 0xC9);
/// Written by the service when it starts, before the first request.
pub const SERVICE_START_WRITES: [(u16, u8); 3] = [(0x0709, 0x05), (0x0708, 0x01), (0x0741, 0x80)];

// ── The 256-byte read-only window, offset N = EC address 0x0400 + N ───────
pub const WINDOW_CPU_RPM_HIGH: usize = 0x64;
pub const WINDOW_CPU_RPM_LOW: usize = 0x65;
/// The power limits in force now, in watts.
pub const WINDOW_PL1: usize = 0x6A;
pub const WINDOW_PL2: usize = 0x6B;
pub const WINDOW_GPU_RPM_HIGH: usize = 0x6C;
pub const WINDOW_GPU_RPM_LOW: usize = 0x6D;

/// The bits of a shared byte that the vendor service owns. A write keeps every
/// other bit as it was.
pub fn owned_bits(address: u16) -> u8 {
    match address {
        APP_PRESENT => APP_PRESENT_BIT,
        GPU_CONTROL => 0x07,
        // Choosing a mode ends fan boost, as it did in the vendor app.
        FAN_MODE => FAN_MODE_PROFILE_BITS | FAN_BOOST_BIT,
        CUSTOM_MODE => CUSTOM_MODE_BIT,
        CUSTOM_MODE_SECOND => CUSTOM_MODE_SECOND_BIT,
        BATTERY_MODE => BATTERY_MODE_BITS,
        KEYBOARD_EVENT => 0x02,
        SPLIT_FAN_TABLES => SPLIT_FAN_TABLES_BIT,
        FAN_TABLE_CONTROL => FAN_TABLE_ON_BIT,
        _ => 0xFF,
    }
}
