//! Logitech G502 HERO RGB mouse controller.
//!
//! Ported from OpenRGB's `LogitechLightspeedController` +
//! `LogitechProtocolCommon` (GPL-2.0-or-later), via
//! `core/devices/logitech_g502.py`. Original authors: TheRogueZeta, Chris M
//! (Dr_No).
//!
//! The G502 HERO uses Logitech's HID++ 2.0 protocol with feature page
//! 0x8070 (RGB Effects 1). Communication is via 20-byte "long FAP" messages
//! sent over USB HID.
//!
//! Device: VID 0x046D, PID 0xC08B (G502 HERO)
//! Interface: 1, Usage Page: 0xFF00

mod hidpp;
mod probe;
use std::collections::HashMap;

use hidapi::{HidApi, HidDevice};

use crate::{DeviceState, Mode, RGBDevice, Zone};

// ── USB identifiers ──────────────────────────────────────────────────────
pub const LOGITECH_VID: u16 = 0x046D;
pub const G502_HERO_PID: u16 = 0xC08B;
pub const LOGITECH_USAGE_PAGE: u16 = 0xFF00;

// ── HID++ protocol constants (from LogitechProtocolCommon.h) ─────────────
const LONG_MESSAGE: u8 = 0x11;
const LONG_MESSAGE_LEN: usize = 20;
const FAP_RESPONSE_LEN: usize = 64;
const PROTOCOL_TIMEOUT_MS: i32 = 300;

const DEFAULT_DEVICE_INDEX: u8 = 0xFF; // wired devices use 0xFF

// Root feature
const HIDPP_PAGE_ROOT_IDX: u8 = 0x00;
const CMD_ROOT_GET_FEATURE: u8 = 0x01;

// Feature pages
const HIDPP_PAGE_DEVICE_NAME_TYPE: u16 = 0x0005;
const HIDPP_PAGE_RGB_EFFECTS1: u16 = 0x8070;
const HIDPP_PAGE_RGB_EFFECTS2: u16 = 0x8071;

// RGB Effects 1 commands (FP8070)
const CMD_RGB_EFFECTS_GET_COUNT: u8 = 0x00;
const CMD_RGB_EFFECTS_GET_INFO: u8 = 0x10;
const CMD_RGB_EFFECTS_GET_CONTROL: u8 = 0x20;

// FP8070 sub-commands
const FP8070_SET_EFFECT: u8 = 0x30;
const FP8070_SET_SW_CTL: u8 = 0x80; // Set software control (direct mode)

// Device name commands
const CMD_DEVICE_NAME_TYPE_GET_COUNT: u8 = 0x01;
const CMD_DEVICE_NAME_TYPE_GET_DEVICE_NAME: u8 = 0x11;
const CMD_DEVICE_NAME_TYPE_GET_TYPE: u8 = 0x21;

// LED modes
const DEVICE_LED_OFF: u16 = 0x0000;
const DEVICE_LED_ON: u16 = 0x0001; // Static / Direct
const DEVICE_LED_SPECTRUM: u16 = 0x0003;
const DEVICE_LED_BREATHING: u16 = 0x000A;

// Brightness range
const BRIGHTNESS_MIN: i32 = 1;
const BRIGHTNESS_MAX: i32 = 100;

/// Shown by a colour effect before any colour was chosen; black looks off.
const UNCHOSEN_COLOR: (u8, u8, u8) = (255, 255, 255);

// Speed range (multiplied by 100 internally)
const SPEED_SLOWEST: i32 = 0xC8; // 200
const SPEED_NORMAL: i32 = 0x32; // 50
const SPEED_FASTEST: i32 = 0x0A; // 10

const LED_LOCATIONS: [&str; 12] = [
    "Unknown", "Primary", "Logo", "Left", "Right", "Combined", "Group One", "Group Two", "Group Three", "Group Four",
    "Group Five", "Group Six",
];

#[derive(Debug, Clone)]
struct FxInfo {
    #[allow(dead_code)] // kept alongside `mode` for future diagnostics; lookups go via mode_to_fx_index
    index: u8,
    #[allow(dead_code)]
    mode: u16,
}

#[derive(Debug, Clone, Default)]
struct LedInfo {
    #[allow(dead_code)]
    location: u16,
    fx: Vec<FxInfo>,
}

/// Logitech G502 HERO gaming mouse (HID++ 2.0 RGB control).
///
/// Protocol: 20-byte "long FAP" messages via USB HID.
/// Packet layout:
///   `[0]`    = 0x11 (long message report ID)
///   `[1]`    = device index (0xFF for wired)
///   `[2]`    = feature index (discovered at init)
///   `[3]`    = feature command
///   `[4-19]` = command data (16 bytes)
pub struct LogitechG502 {
    state: DeviceState,
    dev: Option<HidDevice>,

    device_index: u8,
    rgb_feature_index: u8,
    feature_page: u16,
    device_name: String,
    device_type_byte: u8,
    leds: HashMap<u8, LedInfo>,
    mode_to_fx_index: HashMap<u16, u8>,
}

impl LogitechG502 {
    pub fn new() -> Self {
        let mut state = DeviceState {
            name: "Logitech G502 HERO".to_string(),
            vendor: "Logitech".to_string(),
            description: "G502 HERO Gaming Mouse (HID++ 2.0, VID 046D:C08B)".to_string(),
            device_type: "mouse".to_string(),
            ..Default::default()
        };

        state.zones = vec![Zone::new("Logo", 1)];
        state.modes = vec![
            Mode::new("Off", DEVICE_LED_OFF as u32),
            Mode {
                has_per_led_color: true,
                has_brightness: true,
                brightness_min: BRIGHTNESS_MIN,
                brightness_max: BRIGHTNESS_MAX,
                brightness_default: BRIGHTNESS_MAX,
                ..Mode::new("Static", DEVICE_LED_ON as u32)
            },
            Mode {
                has_per_led_color: true,
                has_speed: true,
                has_brightness: true,
                speed_min: SPEED_FASTEST,
                speed_max: SPEED_SLOWEST,
                speed_default: SPEED_NORMAL,
                brightness_min: BRIGHTNESS_MIN,
                brightness_max: BRIGHTNESS_MAX,
                brightness_default: BRIGHTNESS_MAX,
                ..Mode::new("Breathing", DEVICE_LED_BREATHING as u32)
            },
            Mode {
                has_speed: true,
                has_brightness: true,
                speed_min: SPEED_FASTEST,
                speed_max: SPEED_SLOWEST,
                speed_default: SPEED_NORMAL,
                brightness_min: BRIGHTNESS_MIN,
                brightness_max: BRIGHTNESS_MAX,
                brightness_default: BRIGHTNESS_MAX,
                ..Mode::new("Spectrum Cycle", DEVICE_LED_SPECTRUM as u32)
            },
        ];

        Self {
            state,
            dev: None,
            device_index: DEFAULT_DEVICE_INDEX,
            rgb_feature_index: 0,
            feature_page: 0,
            device_name: String::new(),
            device_type_byte: 0,
            leds: HashMap::new(),
            mode_to_fx_index: HashMap::new(),
        }
    }

    // ── Public-ish helpers used by the RGBDevice impl ─────────────────────

    fn set_direct_mode(&self, direct: bool) {
        let v = if direct { 1u8 } else { 0u8 };
        self.send_fap_long(self.rgb_feature_index, FP8070_SET_SW_CTL, &[v, v]);
    }

    /// Look up the effect index for a given mode value. The device expects
    /// the INDEX (0, 1, 2, ...) in `data[1]` of SET_EFFECT, NOT the mode
    /// value (0x0001, 0x000A, ...) — this mapping is built during
    /// `get_rgb_config()`.
    fn get_fx_index(&self, mode_value: u16) -> u8 {
        self.mode_to_fx_index.get(&mode_value).copied().unwrap_or(0)
    }

    fn send_mode_packet(&self, zone_idx: usize, mode: &Mode, speed: i32, brightness: i32) {
        let fx_index = self.get_fx_index(mode.value as u16);

        let mut data = [0u8; 16];
        data[0] = zone_idx as u8;
        data[1] = fx_index; // Effect index (NOT mode value!)
        if mode.has_per_led_color {
            let (r, g, b) = self.state.zone_colors.get(&zone_idx).copied().unwrap_or(UNCHOSEN_COLOR);
            data[2] = r;
            data[3] = g;
            data[4] = b;
        }
        data[12] = if self.feature_page != HIDPP_PAGE_RGB_EFFECTS1 { 0x01 } else { 0x00 };

        let speed_scaled = (speed * 100) as u16;

        match mode.value as u16 {
            DEVICE_LED_ON => {} // Static — the colour in data[2-4] is all it needs.
            DEVICE_LED_SPECTRUM => {
                data[7] = (speed_scaled >> 8) as u8;
                data[8] = speed_scaled as u8;
                data[9] = brightness.clamp(BRIGHTNESS_MIN, BRIGHTNESS_MAX) as u8;
            }
            DEVICE_LED_BREATHING => {
                data[5] = (speed_scaled >> 8) as u8;
                data[6] = speed_scaled as u8;
                data[8] = brightness.clamp(BRIGHTNESS_MIN, BRIGHTNESS_MAX) as u8;
            }
            DEVICE_LED_OFF => {} // All zeros = off.
            _ => {}
        }

        self.send_fap_long(self.rgb_feature_index, FP8070_SET_EFFECT, &data);
    }
}

impl Default for LogitechG502 {
    fn default() -> Self {
        Self::new()
    }
}

impl RGBDevice for LogitechG502 {
    fn state(&self) -> &DeviceState {
        &self.state
    }
    fn state_mut(&mut self) -> &mut DeviceState {
        &mut self.state
    }

    fn connect(&mut self) -> bool {
        let api = match HidApi::new() {
            Ok(a) => a,
            Err(e) => {
                log::error!("Failed to init HID backend: {e}");
                return false;
            }
        };

        let target = api.device_list().find(|d| {
            d.vendor_id() == LOGITECH_VID && d.product_id() == G502_HERO_PID && d.usage_page() == LOGITECH_USAGE_PAGE
        });

        let Some(info) = target else {
            // Not-found is the normal case when the mouse isn't plugged in —
            // info, not error (open failures below stay errors).
            log::info!(
                "G502 HERO not found (VID {LOGITECH_VID:04X} PID {G502_HERO_PID:04X}, page {LOGITECH_USAGE_PAGE:04X})"
            );
            return false;
        };

        match api.open_path(info.path()) {
            Ok(dev) => {
                self.dev = Some(dev);
                self.state.connected = true;
                log::info!("G502 HERO connected at {:?}", info.path());
            }
            Err(e) => {
                log::error!("Failed to open G502: {e}");
                self.dev = None;
                self.state.connected = false;
                return false;
            }
        }

        self.initialise_device();
        true
    }

    fn disconnect(&mut self) {
        self.dev = None;
        self.state.connected = false;
        log::info!("G502 HERO disconnected");
    }

    fn is_connected(&self) -> bool {
        if !self.state.connected {
            return false;
        }
        let Ok(api) = HidApi::new() else { return self.state.connected };
        
        api.device_list().any(|d| {
            d.vendor_id() == LOGITECH_VID && d.product_id() == G502_HERO_PID && d.usage_page() == LOGITECH_USAGE_PAGE
        })
    }

    /// Set a specific zone to a static color. Sends a SET_EFFECT packet
    /// with the LED_ON effect index + RGB values, enabling software
    /// control mode first so the change persists.
    fn set_color(&mut self, zone_index: usize, r: u8, g: u8, b: u8) {
        if self.dev.is_none() || self.rgb_feature_index == 0 {
            return;
        }
        let zone_index = if zone_index >= self.state.zones.len() { 0 } else { zone_index };

        self.set_direct_mode(true);
        let fx_index = self.get_fx_index(DEVICE_LED_ON);

        let mut data = [0u8; 16];
        data[0] = zone_index as u8;
        data[1] = fx_index;
        data[2] = r;
        data[3] = g;
        data[4] = b;
        data[12] = 0x00;

        self.send_fap_long(self.rgb_feature_index, FP8070_SET_EFFECT, &data);
        self.state.zone_colors.insert(zone_index, (r, g, b));
        log::info!("G502 zone {zone_index} color: #{r:02X}{g:02X}{b:02X} (fx_index={fx_index})");
    }

    fn set_all(&mut self, r: u8, g: u8, b: u8) {
        for i in 0..self.state.zones.len() {
            self.set_color(i, r, g, b);
        }
    }

    fn set_mode(&mut self, mode_index: usize, speed: i32, brightness: i32) {
        if self.dev.is_none() || self.rgb_feature_index == 0 || mode_index >= self.state.modes.len() {
            return;
        }

        // Clamp against the mode's own declared ranges before anything is
        // stored or sent — profile JSON is hand-editable, and a negative
        // speed would wrap through `as u16` in send_mode_packet.
        let mode = self.state.modes[mode_index].clone();
        let brightness = brightness.clamp(BRIGHTNESS_MIN, BRIGHTNESS_MAX);
        let speed = if mode.has_speed { speed.clamp(mode.speed_min, mode.speed_max) } else { speed };
        self.state.active_mode = mode_index;
        self.state.brightness = brightness;
        self.state.last_speed = speed;

        self.set_direct_mode(mode.value as u16 == DEVICE_LED_ON);

        let zone_count = self.state.zones.len();
        for zone_idx in 0..zone_count {
            self.send_mode_packet(zone_idx, &mode, speed, brightness);
        }

        log::info!("G502 mode: {} (speed={speed} brightness={brightness})", mode.name);
    }
}
