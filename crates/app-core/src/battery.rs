//! The battery saver (Linux settings, not the EC). These take seconds.

use battery_hal::{BatteryStatus, Config, Report};

use crate::AppState;

impl AppState {
    pub fn battery_status(&self) -> BatteryStatus {
        battery_hal::read_status()
    }

    pub fn optimize_for_battery(&mut self, config: &Config) -> Report {
        self.battery.apply(config)
    }

    pub fn restore_after_battery_saver(&mut self) -> Report {
        self.battery.restore()
    }

    /// True while there is something to restore.
    pub fn battery_saver_is_on(&self) -> bool {
        self.battery.is_applied()
    }
}
