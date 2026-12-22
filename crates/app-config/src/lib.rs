//! Constants shared by every crate: the EC address map, safety limits, keyboard
//! and RGB layouts, and settings. No logic that touches hardware lives here.

pub mod battery;
pub mod bios_map;
pub mod ec_map;
pub mod gpu;
pub mod keyboard;
pub mod limits;
pub mod model;
pub mod rgb;
pub mod settings;

pub use keyboard::{
    LayoutKey, key_map, keyboard_layout, secondary_zones, sectors, zone_to_key, zone_to_rc,
};
pub use rgb::{MAX_BRIGHTNESS, TOTAL_ZONES, profiles_dir};
pub use settings::GpuTempSource;
