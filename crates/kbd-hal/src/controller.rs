//! The keyboard as the rest of the app sees it: colours, brightness, effects.

use std::collections::HashMap;

use app_config::rgb::{KEY_LIGHT_LEVELS, MAX_BRIGHTNESS, TOTAL_ZONES};

use crate::state::{DEFAULT_COLOR, ZoneColors, STATE_NAME, load_state};
use crate::{KbdError, KbdTransport, anim, protocol};

/// High-level controller — mirrors `KeyboardController` from
/// `core/keyboard_controller.py`, including its cache-then-flush model
/// (`write_zone` updates the cache; `flush_all_zones` pushes to hardware).
pub struct KeyboardController {
    transport: Option<KbdTransport>,
    color_cache: ZoneColors,
    rc_map: HashMap<(u8, u8), (u8, u8, u8)>,
    brightness: u8, // 0-50 hardware range
    /// The effects' colours were given to this keyboard since it was opened.
    palette_sent: bool,
}

impl KeyboardController {
    pub fn new() -> Self {
        // The ITE 8291 protocol can ONLY write the entire 6x21 matrix at
        // once — there is no "set one key" command. So this struct must
        // always hold a complete picture of the desired state, or a partial
        // update silently blacks out every key it doesn't mention.
        //
        // That was a real bug: `rc_map` used to start empty, so on a fresh
        // launch, coloring a few keys turned the whole rest of the keyboard
        // off. (The workaround was to set a global color first, which
        // populated every zone.) Now we seed the full map up front.
        let (color_cache, brightness) = match load_state() {
            Some((cache, brightness)) => {
                log::info!("Restored last keyboard state ({} zones)", cache.len());
                (cache, brightness)
            }
            None => {
                // First ever run (or state file cleared): we can't read the
                // current colors back off the hardware, so assume the
                // documented default rather than black — that way the first
                // partial edit doesn't kill the rest of the keyboard.
                log::info!(
                    "No saved keyboard state; assuming default {:?} for all zones. \
                     The first color change will apply this to any keys you don't set.",
                    DEFAULT_COLOR
                );
                let mut cache = HashMap::new();
                for z in 0..TOTAL_ZONES {
                    cache.insert(z, DEFAULT_COLOR);
                }
                (cache, 50)
            }
        };

        let transport = match KbdTransport::open() {
            Ok(t) => Some(t),
            Err(e) => {
                log::error!("RGB device open failed: {e}");
                None
            }
        };

        let mut this = Self { transport, color_cache, rc_map: HashMap::new(), brightness, palette_sent: false };
        this.rebuild_rc_map();
        this
    }

    /// Rebuild the full (row, col) -> colour map from `color_cache`.
    /// Every mapped zone always gets an entry, so a flush never implicitly
    /// blacks out keys the caller didn't touch.
    pub(crate) fn rebuild_rc_map(&mut self) {
        let zone_to_rc = app_config::keyboard::zone_to_rc();
        self.rc_map.clear();
        for (&zone, &(r, g, b)) in &self.color_cache {
            if let Some(&rc) = zone_to_rc.get(&zone) {
                self.rc_map.insert(rc, (Self::scale(r), Self::scale(g), Self::scale(b)));
            }
        }
    }

    /// Convert 0-50 (internal) -> 0-255 (USB HID range). The conversion itself
    /// lives in `app_config::rgb` because the GUI needs the identical mapping
    /// for the external peripherals.
    pub(crate) fn scale(v: u8) -> u8 {
        app_config::rgb::scale_to_u8(v)
    }

    pub(crate) fn push_key_colors(&mut self) {
        let Some(transport) = &self.transport else { return };
        if self.rc_map.is_empty() {
            return;
        }
        if let Err(e) = protocol::send_key_colors(transport, &self.rc_map, self.brightness) {
            self.report("RGB hardware write error", &e);
        }
    }

    /// Log a failed transfer. A handle whose device dropped off the bus (resume,
    /// port reset) never works again, so it is let go for `connect` to reopen.
    fn report(&mut self, what: &str, error: &KbdError) {
        log::error!("{what}: {error}");
        if matches!(error, KbdError::Usb(rusb::Error::NoDevice | rusb::Error::Io)) {
            self.transport = None;
            self.palette_sent = false;
        }
    }

    /// Persist the current colours + brightness so the next launch starts
    /// from the real state instead of guessing (see `new()` for why that
    /// matters — a partial write with an incomplete map blanks the rest of
    /// the keyboard). Failures are logged, never fatal; this is a
    /// convenience cache, not something the app depends on.
    pub(crate) fn save_state(&self) {
        let mut out = String::with_capacity(self.color_cache.len() * 16);
        out.push_str(&format!("brightness:{}\n", self.brightness));
        let mut zones: Vec<_> = self.color_cache.iter().collect();
        zones.sort_by_key(|(z, _)| **z);
        for (zone, (r, g, b)) in zones {
            out.push_str(&format!("{zone}:{r},{g},{b}\n"));
        }

        if let Err(e) = store::Db::standard().write(STATE_NAME, &out) {
            log::warn!("Could not save the keyboard state: {e}");
        }
    }

    /// Update cache + rc_map for a zone. Call `flush_all_zones()` to push.
    pub fn write_zone(&mut self, zone: u32, r: u8, g: u8, b: u8) -> bool {
        let r = r.min(MAX_BRIGHTNESS);
        let g = g.min(MAX_BRIGHTNESS);
        let b = b.min(MAX_BRIGHTNESS);
        self.color_cache.insert(zone, (r, g, b));
        if let Some(&rc) = app_config::keyboard::zone_to_rc().get(&zone) {
            self.rc_map.insert(rc, (Self::scale(r), Self::scale(g), Self::scale(b)));
        }
        true
    }

    /// Push the entire cached key map to hardware in one call.
    pub fn flush_all_zones(&mut self) {
        self.push_key_colors();
        self.save_state();
    }

    /// Push one animation frame straight to the hardware.
    ///
    /// Deliberately does **not** touch `color_cache` and does **not**
    /// `save_state()`. Two consequences, both wanted:
    ///
    ///  - stopping an animation and touching any normal control repaints the
    ///    user's real colours for free, because the cache still holds them;
    ///  - shutdown's `save_last_state` can't persist whatever random fire
    ///    frame happened to be on screen when the app closed.
    ///
    /// `frame` already holds the chip's 0-255 values, finer than the 0-50 the
    /// stored colours use, so fades have no visible steps.
    pub fn push_frame(&mut self, frame: &anim::Frame) {
        let Some(transport) = &self.transport else { return };
        if let Err(e) = protocol::send_key_colors(transport, frame, self.brightness) {
            self.report("RGB animation frame error", &e);
        }
    }

    /// Push the cached map without persisting — used by `examples/frame_cost`
    /// to time a bare frame. `flush_all_zones` is the one to use elsewhere.
    pub fn push_frame_only(&mut self) {
        self.push_key_colors();
    }

    /// Whether the USB device is actually open. `false` means every colour
    /// call is a silent no-op.
    pub fn is_available(&self) -> bool {
        self.transport.is_some()
    }

    /// Try the USB device again if it was busy or missing; true when it is open.
    /// On success the keys are lit with the colours this program holds.
    pub fn connect(&mut self) -> bool {
        if self.transport.is_some() {
            return true;
        }
        // Not logged: this is retried every second while another program holds it.
        if let Ok(transport) = KbdTransport::open() {
            self.transport = Some(transport);
            self.push_key_colors();
        }
        self.transport.is_some()
    }

    /// Set all zones to one color and push immediately.
    pub fn set_all(&mut self, r: u8, g: u8, b: u8) {
        let r = r.min(MAX_BRIGHTNESS);
        let g = g.min(MAX_BRIGHTNESS);
        let b = b.min(MAX_BRIGHTNESS);
        for z in 0..TOTAL_ZONES {
            self.color_cache.insert(z, (r, g, b));
        }
        let (r8, g8, b8) = (Self::scale(r), Self::scale(g), Self::scale(b));
        self.rc_map = app_config::keyboard::zone_to_rc().values().map(|&rc| (rc, (r8, g8, b8))).collect();

        let Some(transport) = &self.transport else { return };
        let result = if r8 == 0 && g8 == 0 && b8 == 0 {
            protocol::send_turn_off(transport)
        } else {
            protocol::send_monocolor(transport, r8, g8, b8, self.brightness)
        };
        if let Err(e) = result {
            self.report("RGB set_all error", &e);
        }
        self.save_state();
    }

    pub fn get_zone_color(&self, zone: u32) -> Option<(u8, u8, u8)> {
        self.color_cache.get(&zone).copied()
    }

    /// Snapshot of the current per-zone color cache.
    /// Current brightness (0-50), restored from persisted state on startup.
    pub fn brightness(&self) -> u8 {
        self.brightness
    }

    pub fn get_all_colors(&self) -> ZoneColors {
        self.color_cache.clone()
    }

    /// Trigger a hardware effect (rainbow, wave, breathing, ...). See the
    /// module doc comment for the one behavioral fix vs. the original
    /// Python (rainbow now actually works).
    pub fn set_effect(&mut self, name: &str, speed: u8, on_key_press: bool) -> bool {
        let Some(transport) = &self.transport else { return false };
        match protocol::send_effect(transport, name, speed, on_key_press, self.brightness) {
            Ok(()) => {
                log::info!("Hardware effect: {name} (speed={speed})");
                true
            }
            Err(e) => {
                self.report("RGB effect error", &e);
                false
            }
        }
    }

    /// Give the effects the official colours, once; it takes about a second.
    pub fn prepare_effect_palette(&mut self) {
        let Some(transport) = &self.transport else { return };
        if self.palette_sent {
            return;
        }
        match crate::startup::send_effect_palette(transport) {
            Ok(()) => self.palette_sent = true,
            Err(e) => self.report("RGB palette error", &e),
        }
    }

    /// Have the keyboard keep one colour (0-50 per channel) through a power off.
    /// The saved per-key colours are left alone: the next change repaints them.
    pub fn save_startup_colour(&mut self, r: u8, g: u8, b: u8) -> Result<(), KbdError> {
        let Some(transport) = &self.transport else {
            return Err(KbdError::NotFound(crate::PRODUCT_IDS.to_vec()));
        };
        let channel = |value: u8| Self::scale(value.min(MAX_BRIGHTNESS));
        // The save puts this colour in the first slot.
        self.palette_sent = false;
        crate::startup::save_colour(transport, (channel(r), channel(g), channel(b)), self.brightness)
    }

    /// Have the keyboard run one of its own effects after a power off.
    pub fn save_startup_effect(&self, name: &str, speed: u8, on_key_press: bool) -> Result<(), KbdError> {
        let Some(transport) = &self.transport else {
            return Err(KbdError::NotFound(crate::PRODUCT_IDS.to_vec()));
        };
        let effect = protocol::effect_bytes(name, speed, on_key_press)
            .ok_or_else(|| KbdError::UnknownEffect(name.to_string()))?;
        crate::startup::save_effect(transport, effect, self.brightness)
    }

    /// One press of a keyboard light key.
    pub fn step_brightness(&mut self, up: bool) {
        self.set_brightness(next_light_level(self.brightness, up));
    }

    /// Set brightness 0-50.
    pub fn set_brightness(&mut self, level: u8) {
        self.brightness = level.min(50);
        self.save_state();
        let Some(transport) = &self.transport else { return };
        if let Err(e) = protocol::send_brightness(transport, self.brightness) {
            self.report("RGB brightness error", &e);
        }
    }

    /// Return a serializable copy of the current colors (for `profiles`).
    pub fn snapshot(&self) -> ZoneColors {
        self.color_cache.clone()
    }

    /// Restore colors from a snapshot and push to hardware.
    pub fn restore(&mut self, colors: &ZoneColors) {
        for (&zone, &(r, g, b)) in colors {
            if zone < TOTAL_ZONES {
                self.write_zone(zone, r, g, b);
            }
        }
        self.flush_all_zones();
    }
}

impl Default for KeyboardController {
    fn default() -> Self {
        Self::new()
    }
}

/// The next stop above or below; the end stops stay where they are.
fn next_light_level(current: u8, up: bool) -> u8 {
    let next = if up {
        KEY_LIGHT_LEVELS.iter().find(|level| **level > current)
    } else {
        KEY_LIGHT_LEVELS.iter().rev().find(|level| **level < current)
    };
    next.copied().unwrap_or(current)
}

#[cfg(test)]
mod light_key_tests {
    use super::*;

    #[test]
    fn a_press_moves_one_stop_and_ends_stay_put() {
        assert_eq!(next_light_level(25, true), 37);
        assert_eq!(next_light_level(25, false), 12);
        assert_eq!(next_light_level(30, true), 37);
        assert_eq!(next_light_level(50, true), 50);
        assert_eq!(next_light_level(0, false), 0);
    }
}
