//! What the on-screen keyboard should show when the keys are not simply lit
//! with their stored colours. The chip's effects cannot be read back, so the
//! ones that resemble an animation of ours are imitated and the rest named.

use std::time::{Duration, Instant};

use app_config::rgb::{EFFECT_PALETTE, MAX_BRIGHTNESS, scale_to_u8};
use kbd_hal::anim::{Animation, AnimationState, FRAME_INTERVAL, Frame};

/// Purple, the first colour of the official app's palette, for imitations.
const IMITATION_COLOUR: (u8, u8, u8) = (27, 0, 50);

#[derive(Default)]
pub(crate) struct LiveView {
    /// `None` means the stored key colours are what is lit.
    shown: Option<Frame>,
    imitation: Option<(AnimationState, u8)>,
    note: Option<String>,
    /// When the imitation started, and how many frames of time it has covered.
    started: Option<Instant>,
    frames: u32,
}

/// The palette colour of this breath, in the 0-50 range the animation takes.
fn breath_colour(breaths: usize) -> (u8, u8, u8) {
    let (red, green, blue) = EFFECT_PALETTE[breaths % EFFECT_PALETTE.len()];
    let level = |channel: u8| (u16::from(channel) * u16::from(MAX_BRIGHTNESS) / 255) as u8;
    (level(red), level(green), level(blue))
}

fn every_key(colour: (u8, u8, u8)) -> Frame {
    app_config::keyboard::zone_to_rc().values().map(|&cell| (cell, colour)).collect()
}

fn resembles(effect: &str) -> Option<Animation> {
    match effect {
        "breathing" => Some(Animation::Breathe),
        "wave" | "rainbow" => Some(Animation::RainbowFlow),
        "aurora" => Some(Animation::Aurora),
        _ => None,
    }
}

impl LiveView {
    /// Back to the stored key colours.
    pub(crate) fn clear(&mut self) {
        *self = Self::default();
    }

    /// The keyboard shows one colour (0-50 per channel) on every key.
    pub(crate) fn one_colour(&mut self, (red, green, blue): (u8, u8, u8)) {
        self.clear();
        self.shown = Some(every_key((scale_to_u8(red), scale_to_u8(green), scale_to_u8(blue))));
    }

    /// The keyboard runs one of its own effects.
    pub(crate) fn effect(&mut self, name: &str, speed: u8, on_key_press: bool) {
        self.clear();
        let kind = if on_key_press { None } else { resembles(name) };
        match kind {
            Some(kind) => {
                let mut state = AnimationState::new(kind, IMITATION_COLOUR);
                // The official wave command says "to the right".
                if name == "wave" {
                    state.travel_rightwards();
                }
                state.breathe_to_black();
                self.shown = Some(state.tick(speed));
                self.started = Some(Instant::now());
                self.frames = 1;
                self.imitation = Some((state, speed));
                self.note = Some(format!("{name}: the picture is an imitation; the keyboard runs its own."));
            }
            None => {
                self.shown = Some(Frame::new());
                self.note = Some(format!("{name} is running on the keyboard; it cannot be shown here."));
            }
        }
    }

    pub(crate) fn is_moving(&self) -> bool {
        self.imitation.is_some()
    }

    /// Brings an imitation up to the present.
    pub(crate) fn advance(&mut self) {
        let Some(started) = self.started else { return };
        self.advance_to(started.elapsed());
    }

    /// Draws the picture for `time` after the start, however many frames were missed.
    fn advance_to(&mut self, time: Duration) {
        let Some((state, speed)) = self.imitation.as_mut() else { return };
        let wanted = (time.as_millis() / FRAME_INTERVAL.as_millis()) as u32;
        let behind = wanted.saturating_sub(self.frames);
        if behind == 0 {
            return;
        }
        self.frames = wanted;
        state.skip(behind - 1, *speed);
        if state.kind() == Animation::Breathe {
            state.set_color(breath_colour(state.breaths()));
        }
        self.shown = Some(state.tick(*speed));
    }

    pub(crate) fn shown(&self) -> Option<Frame> {
        self.shown.clone()
    }

    pub(crate) fn note(&self) -> Option<String> {
        self.note.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn next_frame(view: &mut LiveView) {
        view.advance_to(FRAME_INTERVAL * (view.frames + 1));
    }

    #[test]
    fn a_saved_colour_is_shown_on_every_key() {
        let mut view = LiveView::default();
        assert!(view.shown().is_none());
        view.one_colour((50, 0, 0));
        let frame = view.shown().unwrap();
        assert!(!frame.is_empty() && frame.values().all(|&colour| colour == (255, 0, 0)));
    }

    /// The column of the reddest key in the space bar's row.
    fn reddest_column(frame: &Frame) -> u8 {
        let in_row = frame.iter().filter(|((row, _), _)| *row == 0);
        let reddest = in_row.max_by_key(|(_, (red, green, blue))| i32::from(*red) * 2 - i32::from(*green) - i32::from(*blue));
        reddest.unwrap().0.1
    }

    #[test]
    fn the_wave_travels_to_the_right() {
        let mut view = LiveView::default();
        view.effect("wave", 5, false);
        // Far enough in that red is in the middle of the row, then a little more.
        for _ in 0..40 {
            next_frame(&mut view);
        }
        let before = reddest_column(&view.shown().unwrap());
        for _ in 0..6 {
            next_frame(&mut view);
        }
        let after = reddest_column(&view.shown().unwrap());
        assert!(after > before, "{before} -> {after}");
    }

    #[test]
    fn breathing_goes_through_the_palette_the_keyboard_was_sent() {
        let mut view = LiveView::default();
        view.effect("breathing", 10, false);
        let mut hues = std::collections::HashSet::new();
        for _ in 0..2000 {
            next_frame(&mut view);
            let (red, green, blue) = *view.shown().unwrap().values().next().unwrap();
            // Only bright frames: the colour of a nearly dark one is rounding.
            if red.max(green).max(blue) > 200 {
                hues.insert((red > 100, green > 100, blue > 100));
            }
        }
        assert!(hues.len() >= 4, "{hues:?}");
    }

    #[test]
    fn imitated_breathing_keeps_the_keyboards_time_at_speed_five() {
        let mut view = LiveView::default();
        view.effect("breathing", 5, false);
        let mut levels = Vec::new();
        // Frames are 33 ms: 2 s up and 2 s down is 121 of them.
        for _ in 0..185 {
            next_frame(&mut view);
            let (red, green, blue) = *view.shown().unwrap().values().next().unwrap();
            levels.push(red.max(green).max(blue));
        }
        assert!(levels[55..65].iter().any(|&level| level > 200), "bright after 2 s: {levels:?}");
        assert!(levels[115..125].iter().any(|&level| level <= 3), "black after 4 s: {levels:?}");
        assert!(levels[175..].iter().any(|&level| level > 200), "next colour is up at 6 s: {levels:?}");
    }

    #[test]
    fn late_frames_do_not_leave_the_picture_behind() {
        let mut steady = LiveView::default();
        let mut late = LiveView::default();
        steady.effect("breathing", 5, false);
        late.effect("breathing", 5, false);
        for _ in 0..60 {
            next_frame(&mut steady);
        }
        late.advance_to(FRAME_INTERVAL * steady.frames);
        assert_eq!(late.shown(), steady.shown());
    }

    #[test]
    fn a_wave_moves_and_a_key_press_effect_is_only_named() {
        let mut view = LiveView::default();
        view.effect("wave", 10, false);
        let first = view.shown().unwrap();
        next_frame(&mut view);
        assert!(view.is_moving() && view.shown().unwrap() != first);
        view.effect("reactive", 5, true);
        assert!(!view.is_moving() && view.shown().unwrap().is_empty());
        assert!(view.note().unwrap().contains("reactive"));
        view.clear();
        assert!(view.shown().is_none() && view.note().is_none());
    }
}
