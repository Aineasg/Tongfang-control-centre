//! The external Redragon keyboard and Logitech mouse.

use rgb_devices::RGBDevice;

use crate::AppState;

impl AppState {
    /// Look for the external devices again, for one plugged in since the start.
    pub fn reconnect_devices(&mut self) {
        // A dropped device still says it is connected, so both are reopened.
        self.redragon.connect();
        self.logitech.connect();
    }

    pub fn redragon_connected(&self) -> bool {
        self.redragon.is_connected()
    }

    pub fn logitech_connected(&self) -> bool {
        self.logitech.is_connected()
    }

    pub fn set_redragon_effect(&mut self, mode_index: usize, speed: i32) {
        const FULL_BRIGHTNESS: i32 = 100;
        self.redragon.set_mode(mode_index, speed, FULL_BRIGHTNESS);
    }

    pub fn set_redragon_color(&mut self, red: u8, green: u8, blue: u8) {
        self.redragon.set_all(red, green, blue);
    }

    pub fn set_logitech_color(&mut self, red: u8, green: u8, blue: u8) {
        self.logitech.set_all(red, green, blue);
    }
}
