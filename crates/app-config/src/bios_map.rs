//! The vendor's firmware settings variable: `NVRAM_STRUCT` in its service.
//! Offsets are into the 180 data bytes. The menu switch was confirmed on this
//! laptop 2026-12-19; the others come from the same structure.

pub const BIOS_VARIABLE: &str =
    "/sys/firmware/efi/efivars/OemMagicVariable-9f33f85c-13ca-4fd1-9c4a-96217722c593";
/// efivarfs puts 4 bytes of attributes in front of the data.
pub const BIOS_ATTRIBUTE_LENGTH: usize = 4;
pub const BIOS_DATA_LENGTH: usize = 180;

pub const COLOR_CALIBRATION_SUPPORT: usize = 0x0D;
pub const MEMORY_OVERCLOCK_SWITCH: usize = 0x33;
/// Two bytes, low first, in millivolts; so is the maximum.
pub const VOLTAGE_OFFSET_VALUE: usize = 0x3A;
pub const VOLTAGE_OFFSET_MAXIMUM: usize = 0x3C;
pub const AC_RECOVERY_SUPPORT: usize = 0x5E;
pub const AC_RECOVERY_STATUS: usize = 0x5F;
pub const MEMORY_OVERCLOCK_SUPPORT: usize = 0x60;
pub const VOLTAGE_OFFSET_SUPPORT: usize = 0x6D;
pub const OC_MENU_SUPPORT: usize = 0x6E;
pub const OC_MENU_SWITCH: usize = 0x6F;

/// The root-owned copy of `tools/oc_menu.py` that changes the menu switch.
pub const OC_MENU_HELPER: &str = "/usr/local/sbin/control-center-oc-menu";
