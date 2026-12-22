//! The built-in ITE 8291 keyboard: colours, firmware effects and animations.

use std::collections::HashMap;
use std::time::Duration;

use kbd_hal::anim::{Animation, AnimationState, FRAME_INTERVAL, Frame};

use crate::AppState;

impl AppState {
    pub fn keyboard_colors(&self) -> HashMap<u32, (u8, u8, u8)> {
        self.keyboard.get_all_colors()
    }

    /// 0-50.
    pub fn keyboard_brightness(&self) -> u8 {
        self.keyboard.brightness()
    }

    /// False while another program holds the keyboard; tries again each call.
    pub fn connect_keyboard(&mut self) -> bool {
        self.keyboard.connect()
    }

    /// Colour several keys with one update of the keyboard.
    pub fn set_keyboard_zones(&mut self, zones: &[(u32, u8, u8, u8)]) {
        self.stop_animation();
        for &(zone, red, green, blue) in zones {
            self.keyboard.write_zone(zone, red, green, blue);
        }
        self.keyboard.flush_all_zones();
    }

    pub fn set_all_keys(&mut self, red: u8, green: u8, blue: u8) {
        self.stop_animation();
        self.keyboard.set_all(red, green, blue);
    }

    /// The colour the keyboard shows by itself after a power off.
    pub fn save_startup_colour(&mut self, red: u8, green: u8, blue: u8) -> Result<(), String> {
        self.stop_animation();
        self.keyboard.save_startup_colour(red, green, blue).map_err(|error| error.to_string())?;
        // The keyboard now shows that one colour; the stored layout is kept.
        self.live.one_colour((red, green, blue));
        Ok(())
    }

    pub fn set_keyboard_brightness(&mut self, level: u8) {
        self.keyboard.set_brightness(level);
    }

    pub fn step_keyboard_brightness(&mut self, up: bool) {
        self.keyboard.step_brightness(up);
    }

    /// The effect the keyboard runs by itself after a power off.
    pub fn save_startup_effect(&mut self, name: &str, speed: u8, on_key_press: bool) -> Result<(), String> {
        self.stop_animation();
        self.keyboard.save_startup_effect(name, speed, on_key_press).map_err(|error| error.to_string())?;
        self.live.effect(name, speed, on_key_press);
        Ok(())
    }

    /// An effect the keyboard chip runs by itself. False when it failed.
    pub fn set_keyboard_effect(&mut self, name: &str, speed: u8, on_key_press: bool) -> bool {
        self.stop_animation();
        self.keyboard.prepare_effect_palette();
        let worked = self.keyboard.set_effect(name, speed, on_key_press);
        if worked {
            self.live.effect(name, speed, on_key_press);
        }
        worked
    }

    /// Start an animation drawn by this program. False for an unknown name.
    pub fn start_animation(&mut self, name: &str, color: (u8, u8, u8), speed: u8) -> bool {
        let Some(kind) = Animation::from_name(name) else {
            return false;
        };
        self.animation_speed = speed;
        self.live.clear();
        match &mut self.animation {
            // Keeping the running one means a new speed or colour does not restart it.
            Some(state) if state.kind() == kind => state.set_color(color),
            _ => self.animation = Some(AnimationState::new(kind, color)),
        }
        true
    }

    /// The colours set before the animation come back with the next change.
    pub fn stop_animation(&mut self) {
        self.animation = None;
        self.live.clear();
    }

    /// Stop and repaint the saved colours at once.
    pub fn stop_animation_and_repaint(&mut self) {
        self.stop_animation();
        self.keyboard.flush_all_zones();
    }

    /// How long to wait between frames; `None` when nothing moves. An imitation
    /// is only for the eyes, so it stands still while the window is hidden.
    pub fn animation_frame_interval(&self, window_shown: bool) -> Option<Duration> {
        let moving = self.animation.is_some() || (window_shown && self.live.is_moving());
        moving.then_some(FRAME_INTERVAL)
    }

    /// Draw one frame, and return what the on-screen keyboard should show.
    pub fn animation_tick(&mut self) -> Option<Frame> {
        let Some(state) = self.animation.as_mut() else {
            self.live.advance();
            return self.live.shown();
        };
        let frame = state.tick(self.animation_speed);
        self.keyboard.push_frame(&frame);
        Some(frame)
    }

    /// What is lit now when it is not the stored key colours, and a remark on it.
    pub fn keyboard_picture(&self) -> (Option<Frame>, Option<String>) {
        (self.live.shown(), self.live.note())
    }
}
