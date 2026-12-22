//! Host-rendered keyboard animations.
//!
//! ## Why these exist alongside the hardware effects
//!
//! The ITE 8291's built-in effects (`protocol::effect_def`) are firmware —
//! nine fixed patterns, and the only parameter you get is a speed byte. Most
//! of them ignore your chosen colour entirely and light up in the chip's own
//! random palette. Nothing in that list can be improved on from here.
//!
//! These animations instead render every frame on the host and push the whole
//! 6×21 matrix over USB, so they can use the actual key geometry and the
//! user's colour. That is also the only way to get fire: there is no fire
//! effect in the firmware, and probing undocumented effect IDs on this
//! hardware is explicitly out of scope (project policy: no probing of
//! undocumented hardware).
//!
//! ## Purity
//!
//! `tick()` moves one frame on and returns it. It performs no I/O and
//! opens nothing — the caller (the GUI's hardware worker) owns both the timing
//! and the USB handle. That keeps this unit-testable without a keyboard
//! attached, which matters because nobody can eyeball a regression in a
//! 21-column gradient.
//!
//! ## Geometry
//!
//! Row 0 is the **bottom** (space bar) and row 5 the function row — see
//! `app_config::keyboard::zone_to_rc`. Fire therefore rises from row 0 towards
//! row 5. Only cells that have a real LED behind them are emitted; the caller
//! must not invent entries for unmapped cells or it will light keys that
//! physically have no LED.

use std::collections::HashMap;
use std::time::Duration;

use app_config::rgb::scale_to_u8;

/// Steps of one breath: about 4 seconds at speed 5, as timed on the keyboard.
const BREATH_STEPS: f64 = 100.0;

/// Every animation draws at this rate, about 30 a second. Speed changes how far
/// each frame moves, so a slow animation stays smooth.
pub const FRAME_INTERVAL: Duration = Duration::from_millis(33);

/// One rendered frame: ITE matrix cell → colour, in the chip's full 0-255 range.
pub type Frame = HashMap<(u8, u8), (u8, u8, u8)>;

pub const NUM_ROWS: usize = 6;
pub const NUM_COLS: usize = 21;

/// The animations offered in the UI, in display order.
///
/// Names are what the GUI shows and what `from_name` accepts; keep them in
/// sync with the `ANIMATIONS` array in the GUI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Animation {
    /// Doom-style fire rising from the space bar to the function row.
    Fire,
    /// Hue sweep across the board — a true 21-column gradient, where the
    /// firmware's "wave" only manages a handful of coarse bands.
    RainbowFlow,
    /// Smooth sine fade on *your* colour. The firmware's "breathing" ignores
    /// the colour you picked and uses its own random palette.
    Breathe,
    /// Slow drifting cool-toned wash, like light through water.
    Aurora,
}

impl Animation {
    pub const ALL: [Animation; 4] =
        [Animation::Fire, Animation::RainbowFlow, Animation::Breathe, Animation::Aurora];

    pub fn name(self) -> &'static str {
        match self {
            Animation::Fire => "fire",
            Animation::RainbowFlow => "rainbow flow",
            Animation::Breathe => "breathe",
            Animation::Aurora => "aurora glow",
        }
    }

    pub fn from_name(name: &str) -> Option<Animation> {
        Animation::ALL.into_iter().find(|a| a.name() == name)
    }

    /// Seconds one animation step lasts at speed 5, the middle of the slider.
    /// Fire is slower: faster than this it reads as noise rather than flame.
    fn step_seconds(self) -> f64 {
        match self {
            Animation::Fire => 0.070,
            Animation::RainbowFlow => 0.033,
            Animation::Breathe => 0.040,
            Animation::Aurora => 0.040,
        }
    }

    /// Steps to advance per frame for a speed of 1 (slowest) to 10 (fastest).
    /// Speed 1 is 2.5 times slower than speed 5; the pace doubles every 3 notches.
    pub fn pace(self, speed: u8) -> f64 {
        let speed = f64::from(speed.clamp(1, 10));
        let slowdown = 2.5 * 0.5f64.powf((speed - 1.0) / 3.0);
        FRAME_INTERVAL.as_secs_f64() / (self.step_seconds() * slowdown)
    }
}

/// Live animation state. Created once when an animation starts, ticked by the
/// worker, dropped when it stops.
pub struct AnimationState {
    kind: Animation,
    /// The colour the user picked, 0-50 per channel. Used by the animations
    /// that are *about* a colour; Fire and RainbowFlow define their own.
    color: (u8, u8, u8),
    /// Steps taken so far, with fractions. Drives the periodic animations.
    t: f64,
    /// Fire's heat field, row-major, 0.0 (cold) to 1.0 (white hot).
    heat: Vec<f32>,
    /// The step before `heat`; frames in between blend the two.
    previous_heat: Vec<f32>,
    /// How far between those two steps the fire is, 0.0 to 1.0.
    fire_progress: f64,
    /// The rainbow sweep travels left as drawn; this sends it right.
    rightwards: bool,
    /// The breathing animation stays faintly lit; the chip's effect goes black.
    to_black: bool,
    /// Deterministic PRNG. A real RNG crate would be a new dependency for
    /// this one use, and reproducibility makes the tests meaningful.
    rng: u32,
}

impl AnimationState {
    pub fn new(kind: Animation, color: (u8, u8, u8)) -> Self {
        Self {
            kind,
            color,
            t: 0.0,
            heat: vec![0.0; NUM_ROWS * NUM_COLS],
            previous_heat: vec![0.0; NUM_ROWS * NUM_COLS],
            fire_progress: 0.0,
            rightwards: false,
            to_black: false,
            // Any odd constant works; this one is arbitrary.
            rng: 0x2545_F491,
        }
    }

    pub fn travel_rightwards(&mut self) {
        self.rightwards = true;
    }

    pub fn breathe_to_black(&mut self) {
        self.to_black = true;
    }

    /// Whole breaths finished by the breathing animation.
    pub fn breaths(&self) -> usize {
        (self.t / BREATH_STEPS) as usize
    }

    pub fn kind(&self) -> Animation {
        self.kind
    }

    /// Let a running animation follow the colour picker without restarting.
    pub fn set_color(&mut self, color: (u8, u8, u8)) {
        self.color = color;
    }

    /// xorshift32 — small, fast, no dependency, and seeded deterministically
    /// so `tick` is reproducible in tests.
    fn next_rand(&mut self) -> u32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        self.rng
    }

    fn rand_f32(&mut self) -> f32 {
        (self.next_rand() >> 8) as f32 / (1u32 << 24) as f32
    }

    /// Passes over frames nobody will see. Only for the periodic animations;
    /// fire has to be stepped to stay a flame.
    pub fn skip(&mut self, frames: u32, speed: u8) {
        self.t += self.kind.pace(speed) * f64::from(frames);
    }

    /// Advance one frame and return the cells to light.
    ///
    /// Only cells present in `zone_to_rc` are emitted — writing to an unmapped
    /// cell would be a no-op at best, and the point of rendering per-key is to
    /// respect the real layout.
    pub fn tick(&mut self, speed: u8) -> Frame {
        let pace = self.kind.pace(speed);
        self.t += pace;
        match self.kind {
            Animation::Fire => self.tick_fire(pace),
            Animation::RainbowFlow => self.tick_rainbow(),
            Animation::Breathe => self.tick_breathe(),
            Animation::Aurora => self.tick_aurora(),
        }
    }

    // ── Fire ─────────────────────────────────────────────────────────────
    //
    // The Doom fire algorithm, adapted to a 6-row grid. Classic Doom had 100+
    // rows to decay over; with six, a per-row decay tuned for a tall buffer
    // would burn out by row 2. The cooling below is scaled so the flame
    // reliably reaches the function row while still flickering.

    fn tick_fire(&mut self, pace: f64) -> Frame {
        self.fire_progress += pace;
        while self.fire_progress >= 1.0 {
            self.previous_heat.clone_from(&self.heat);
            self.step_fire();
            self.fire_progress -= 1.0;
        }
        let blend = self.fire_progress as f32;
        let mut frame = Frame::new();
        for (&(row, col), _) in Self::mapped_cells() {
            let cell = row as usize * NUM_COLS + col as usize;
            let heat = self.previous_heat[cell] + (self.heat[cell] - self.previous_heat[cell]) * blend;
            frame.insert((row, col), fire_palette(heat));
        }
        frame
    }

    fn step_fire(&mut self) {
        // The bottom row is the fuel. Each column drifts towards a new random
        // heat, mostly low with a few hot spots, so tongues rise and fall
        // instead of the whole row sparkling.
        for col in 0..NUM_COLS {
            let spot = self.rand_f32();
            let target = 0.55 + 0.75 * spot * spot;
            self.heat[col] += (target - self.heat[col]) * 0.55;
        }

        // Each cell takes heat from the row below, sometimes from one column
        // aside (the licking motion), softened by its neighbours.
        for row in (1..NUM_ROWS).rev() {
            for col in 0..NUM_COLS {
                let drift = (self.next_rand() % 3) as i32 - 1; // -1, 0, or +1
                let source = (col as i32 + drift).clamp(0, NUM_COLS as i32 - 1) as usize;
                let below = (row - 1) * NUM_COLS;
                let left = self.heat[below + source.saturating_sub(1)];
                let right = self.heat[below + (source + 1).min(NUM_COLS - 1)];
                let rising = 0.7 * self.heat[below + source] + 0.15 * (left + right);
                let draught = self.rand_f32();
                let cooling = 0.03 + 0.3 * draught * draught;
                self.heat[row * NUM_COLS + col] = (rising - cooling).max(0.0);
            }
        }
    }

    // ── Rainbow flow ─────────────────────────────────────────────────────

    fn tick_rainbow(&mut self) -> Frame {
        let phase = if self.rightwards { -self.t * 0.012 } else { self.t * 0.012 };
        let mut frame = Frame::new();
        for (&(row, col), _) in Self::mapped_cells() {
            // Diagonal sweep: the row term tilts the bands so they travel
            // across the board rather than straight down it.
            let hue = (col as f64 / NUM_COLS as f64) * 0.85 + (row as f64 / NUM_ROWS as f64) * 0.15 + phase;
            frame.insert((row, col), hsv_to_hw(hue.rem_euclid(1.0), 1.0, 1.0));
        }
        frame
    }

    // ── Breathe ──────────────────────────────────────────────────────────

    fn tick_breathe(&mut self) -> Frame {
        // Sine, offset so it never reaches full black — a keyboard that goes
        // completely dark on every cycle reads as broken rather than breathing.
        //
        // 0.0 to 1.0 over the breath.
        let phase = (self.t % BREATH_STEPS) / BREATH_STEPS;
        let faintest = if self.to_black { 0.0 } else { 0.12 };
        let level = faintest + (1.0 - faintest) * (0.5 - 0.5 * (phase * std::f64::consts::TAU).cos());
        let (r, g, b) = self.color;
        // The picked colour is 0-50; the frame is 0-255.
        let scale = |v: u8| (f64::from(scale_to_u8(v)) * level).round() as u8;
        let lit = (scale(r), scale(g), scale(b));

        let mut frame = Frame::new();
        for (&rc, _) in Self::mapped_cells() {
            frame.insert(rc, lit);
        }
        frame
    }

    // ── Aurora glow ──────────────────────────────────────────────────────

    fn tick_aurora(&mut self) -> Frame {
        let phase = self.t * 0.008;
        let mut frame = Frame::new();
        for (&(row, col), _) in Self::mapped_cells() {
            let x = col as f64 / NUM_COLS as f64;
            let y = row as f64 / NUM_ROWS as f64;
            // Two offset waves beating against each other — a single sine
            // reads as a metronome, two at different rates never quite repeat.
            let a = ((x * 2.4 + phase * 5.0) * std::f64::consts::TAU).sin();
            let b = ((y * 1.3 - phase * 3.0) * std::f64::consts::TAU).sin();
            let blend = (a * 0.6 + b * 0.4 + 1.0) / 2.0;
            // Teal → violet, the range that actually looks like an aurora.
            let hue = 0.45 + blend * 0.25;
            let value = 0.35 + blend * 0.65;
            frame.insert((row, col), hsv_to_hw(hue, 0.85, value));
        }
        frame
    }

    /// Every ITE cell that has a real LED behind it.
    fn mapped_cells() -> impl Iterator<Item = (&'static (u8, u8), &'static u32)> {
        // zone_to_rc is zone → (row, col); we want the cells, and the reverse
        // direction is only needed for debugging, so iterate and swap.
        static CELLS: std::sync::OnceLock<HashMap<(u8, u8), u32>> = std::sync::OnceLock::new();
        CELLS
            .get_or_init(|| app_config::keyboard::zone_to_rc().iter().map(|(&z, &rc)| (rc, z)).collect())
            .iter()
    }
}

/// Heat (0.0-1.0) → 0-255 colour, along a black → red →
/// orange → yellow → white ramp. Anything below the first stop stays off, so
/// the flame has a dark edge instead of a permanent dim glow across the board.
fn fire_palette(h: f32) -> (u8, u8, u8) {
    const M: f32 = 255.0;
    let h = h.clamp(0.0, 1.0);
    if h < 0.15 {
        return (0, 0, 0);
    }
    // Normalised position along the lit part of the ramp.
    let t = (h - 0.15) / 0.85;
    let (r, g) = if t < 0.4 {
        // Black → red, so the flame's edge fades instead of popping.
        (t / 0.4, 0.0)
    } else if t < 0.7 {
        // Red → orange.
        (1.0, 0.4 * (t - 0.4) / 0.3)
    } else {
        // Orange → yellow at the hottest. No white: it reads as a flash.
        (1.0, 0.4 + 0.45 * ((t - 0.7) / 0.3).min(1.0))
    };
    ((r * M).round() as u8, (g * M).round() as u8, 0)
}

/// HSV (all 0.0-1.0) → 0-255 colour.
fn hsv_to_hw(h: f64, s: f64, v: f64) -> (u8, u8, u8) {
    const M: f64 = 255.0;
    let h = h.rem_euclid(1.0) * 6.0;
    let i = h.floor() as i32;
    let f = h - i as f64;
    let p = v * (1.0 - s);
    let q = v * (1.0 - s * f);
    let t = v * (1.0 - s * (1.0 - f));
    let (r, g, b) = match i.rem_euclid(6) {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    };
    ((r * M).round() as u8, (g * M).round() as u8, (b * M).round() as u8)
}

#[cfg(test)]
mod tests;
