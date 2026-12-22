//! Everything the GUI can ask for, with no knowledge of windows or widgets.
//!
//! `AppState` owns the lighting, GPU and battery handles; its methods are
//! grouped by area, one file each. `EcDesk` owns the EC. Each belongs to one thread.

mod battery;
mod bios;
mod custom_store;
mod devices;
mod ec;
pub mod gpu_overclock;
mod keyboard;
mod live_view;
mod saved_profiles;

use app_config::GpuTempSource;
use battery_hal::BatteryOptimizer;
use gpu_hal::{GpuInfo, GpuReader};
use kbd_hal::KeyboardController;
use kbd_hal::anim::AnimationState;
pub use kbd_hal::reacts_to_keys;
use rgb_devices::RGBDevice;
use rgb_devices::evision_k552::EvisionK552;
use rgb_devices::logitech_g502::LogitechG502;

// Re-exported so the GUI needs no direct dependency on the hardware crates
// for the types it shows.
pub use kbd_hal::anim;
pub use bios::{BiosSettings, oc_menu_helper_installed, read_bios_settings, set_oc_menu};
pub use custom_store::CustomSlots;
pub use gpu_hal::lact::ClockOffsets;
pub use ec::EcDesk;

pub struct AppState {
    gpu: GpuReader,
    keyboard: KeyboardController,
    redragon: EvisionK552,
    logitech: LogitechG502,
    battery: BatteryOptimizer,
    animation: Option<AnimationState>,
    animation_speed: u8,
    /// What is lit when it is not the stored key colours.
    live: live_view::LiveView,
}

impl AppState {
    pub fn new() -> Self {
        let mut redragon = EvisionK552::new();
        if !redragon.connect() {
            log::info!("Redragon K552 is not connected");
        }
        let mut logitech = LogitechG502::new();
        if !logitech.connect() {
            log::info!("Logitech G502 is not connected");
        }
        Self {
            gpu: GpuReader::new(GpuTempSource::Auto),
            keyboard: KeyboardController::new(),
            redragon,
            logitech,
            battery: BatteryOptimizer::new(),
            animation: None,
            animation_speed: 5,
            live: live_view::LiveView::default(),
        }
    }

    pub fn gpu_info(&mut self) -> GpuInfo {
        self.gpu.get_gpu_info()
    }

    /// Keep the lighting for next time.
    pub fn shutdown(&mut self) {
        self.save_last_state();
    }
}

impl Default for AppState {
    fn default() -> Self {
        Self::new()
    }
}
