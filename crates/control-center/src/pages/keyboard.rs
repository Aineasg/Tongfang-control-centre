//! The Keyboard page: the keys, and colour and brightness under them.

use std::collections::HashSet;

use app_config::keyboard::{key_map, secondary_zones};
use eframe::egui;

use crate::app::App;
use crate::keyboard_stroke::{ClickMode, Stroke};
use crate::messages::{Cmd, Telemetry};
use crate::theme::{WARN, color_from_keyboard};
use crate::wheel;
use crate::widgets::{caption, card, swatches, title};

/// The keyboard's own top level for a colour channel and for brightness.
const HIGHEST_LEVEL: u8 = 50;

pub(crate) struct KeyboardForm {
    pub(crate) mode: ClickMode,
    pub(crate) stroke: Option<Stroke>,
    pub(crate) selected_keys: HashSet<&'static str>,
    /// Set once the selection has a colour: the next pick starts a new one.
    pub(crate) selection_coloured: bool,
    /// In the keyboard's 0-50 range.
    pub(crate) color: [u8; 3],
    /// In Paint mode a new colour fills the keyboard; off, it only loads the brush.
    pub(crate) fill_all: bool,
    /// The colour the keys last saw, to notice a change.
    applied_color: [u8; 3],
    brightness: u8,
    /// What "Backlight" returns to after being switched off.
    brightness_before_off: u8,
    /// Light key presses already shown by the slider.
    seen_key_presses: u64,
    pub(super) effect_speed: u8,
    /// For the effects that can light only around pressed keys.
    pub(super) on_key_press: bool,
    pub(super) active_effect: Option<&'static str>,
    /// An animation drawn by this app; it and an effect replace each other.
    pub(super) active_animation: Option<&'static str>,
    pub(super) animation_speed: u8,
    pub(super) profile_name: String,
    /// The first real reading sets the picker once.
    seeded: bool,
}

impl Default for KeyboardForm {
    fn default() -> Self {
        Self {
            mode: ClickMode::default(),
            stroke: None,
            selected_keys: HashSet::new(),
            selection_coloured: false,
            color: [HIGHEST_LEVEL; 3],
            applied_color: [HIGHEST_LEVEL; 3],
            fill_all: true,
            brightness: HIGHEST_LEVEL,
            brightness_before_off: HIGHEST_LEVEL,
            seen_key_presses: 0,
            effect_speed: 5,
            on_key_press: false,
            active_effect: None,
            active_animation: None,
            animation_speed: 5,
            profile_name: String::new(),
            seeded: false,
        }
    }
}

impl KeyboardForm {
    /// Colouring keys ends any effect or animation, so none stays highlighted.
    pub(super) fn stop_showing_running(&mut self) {
        self.active_animation = None;
        self.active_effect = None;
    }

    /// Drops a selection that already has its colour, so that choosing the next
    /// keys and a new colour leaves the earlier keys alone.
    pub(super) fn begin_new_selection(&mut self) {
        if self.selection_coloured {
            self.selected_keys.clear();
            self.selection_coloured = false;
        }
    }

    /// Opens on the colour and brightness the keyboard already shows.
    pub(crate) fn follow(&mut self, view: &Telemetry) {
        if view.light_key_presses != self.seen_key_presses {
            self.seen_key_presses = view.light_key_presses;
            self.brightness = view.keyboard_brightness.min(HIGHEST_LEVEL);
        }
        if self.seeded || view.keyboard_colors.is_empty() {
            return;
        }
        self.seeded = true;
        self.brightness = view.keyboard_brightness.min(HIGHEST_LEVEL);
        let mut counts = std::collections::HashMap::new();
        for &color in view.keyboard_colors.values() {
            if color != (0, 0, 0) {
                *counts.entry(color).or_insert(0) += 1;
            }
        }
        if let Some(((red, green, blue), _)) = counts.into_iter().max_by_key(|&(_, count)| count) {
            self.color = [red, green, blue];
            self.applied_color = self.color;
        }
    }
}

/// Every LED zone of the keys; wide keys have more than one.
pub(super) fn zones_of(
    keys: impl Iterator<Item = &'static str>,
    [red, green, blue]: [u8; 3],
) -> Vec<(u32, u8, u8, u8)> {
    let primary = key_map();
    let secondary = secondary_zones();
    let mut zones = Vec::new();
    for key in keys {
        let first = primary.get(key).into_iter();
        let rest = secondary.get(key).into_iter().flatten();
        for &zone in first.chain(rest) {
            zones.push((zone, red, green, blue));
        }
    }
    zones
}

/// A full-screen colour picker button beside the fixed colours.
fn picker(ui: &mut egui::Ui, color: &mut [u8; 3]) {
    let shown = color_from_keyboard(*color);
    let mut screen = [shown.r(), shown.g(), shown.b()];
    if ui.color_edit_button_srgb(&mut screen).on_hover_text("Any colour").changed() {
        // Screen colours go to 255, the keyboard's to 50.
        *color = screen.map(|channel| (u16::from(channel) * u16::from(HIGHEST_LEVEL) / 255) as u8);
    }
}

impl App {
    pub(crate) fn keyboard_page(&mut self, ui: &mut egui::Ui) {
        title(ui, "Keyboard", "Colour single keys, groups or the whole keyboard.");
        if self.view.keyboard_missing {
            let warning = "The keyboard is not connected: another program is using it, often a second \
                           Control Center window. Close that one and this reconnects by itself.";
            ui.colored_label(WARN, warning);
        }
        self.keyboard_shortcuts(ui);
        card().show(ui, |ui| self.keyboard_grid(ui));
        ui.add_space(10.0);
        ui.columns(2, |columns| {
            card().show(&mut columns[0], |ui| {
                // Brightness first: it is used most and must not need scrolling.
                self.brightness_controls(ui);
                ui.separator();
                self.colour_controls(ui);
            });
            card().show(&mut columns[1], |ui| {
                self.effect_controls(ui);
                ui.separator();
                self.animation_controls(ui);
                ui.separator();
                self.profile_controls(ui);
            });
        });
        self.follow_colour();
    }

    /// A new colour reaches the selected keys and a running animation at once.
    fn follow_colour(&mut self) {
        if self.keyboard.color == self.keyboard.applied_color {
            return;
        }
        self.keyboard.applied_color = self.keyboard.color;
        match self.keyboard.active_animation {
            Some(name) => self.start_animation(name),
            None => self.apply_colour(),
        }
    }

    /// The picked colour goes where the current way of working puts it.
    fn apply_colour(&mut self) {
        if self.keyboard.mode == ClickMode::Select {
            self.colour_selected();
        } else if self.keyboard.fill_all {
            self.fill_all_keys();
        }
    }

    fn colour_controls(&mut self, ui: &mut egui::Ui) {
        ui.strong("Colour");
        ui.horizontal_wrapped(|ui| {
            picker(ui, &mut self.keyboard.color);
            if let Some(color) = swatches(ui, Some(self.keyboard.color)) {
                self.keyboard.color = color;
                // Also when the colour is unchanged: the keys may not have it yet.
                self.apply_colour();
                self.keyboard.applied_color = color;
            }
        });
        for (channel, name) in self.keyboard.color.iter_mut().zip(["Red", "Green", "Blue"]) {
            let slider = ui.add(egui::Slider::new(channel, 0..=HIGHEST_LEVEL).text(name));
            wheel::adjust(ui, &slider, channel, 0, HIGHEST_LEVEL);
        }
        self.colour_buttons(ui);
        ui.separator();
        self.startup_controls(ui);
    }

    /// One button for whatever the keyboard can keep through a power off.
    fn startup_controls(&mut self, ui: &mut egui::Ui) {
        let form = &self.keyboard;
        let (what, command) = if let Some(name) = form.active_effect {
            let command = Cmd::KeyboardStartupEffect(name.to_string(), form.effect_speed, form.on_key_press);
            (format!("Saves the {name} effect."), Some(command))
        } else if form.active_animation.is_some() {
            ("This animation is drawn by the app, so the keyboard cannot keep it.".to_string(), None)
        } else {
            let [red, green, blue] = form.color;
            let what = "Saves the picked colour on all keys. A layout of several colours cannot be stored \
                        in the keyboard; save it as a profile.";
            (what.to_string(), Some(Cmd::KeyboardStartup(red, green, blue)))
        };
        let clicked = ui.add_enabled(command.is_some(), egui::Button::new("Save as start-up")).clicked();
        caption(ui, &what);
        if clicked && let Some(command) = command {
            self.send(command);
        }
    }

    fn colour_buttons(&mut self, ui: &mut egui::Ui) {
        if self.keyboard.mode == ClickMode::Paint {
            ui.checkbox(&mut self.keyboard.fill_all, "A new colour fills all keys");
            if !self.keyboard.fill_all {
                caption(ui, "The colour is your brush: click or drag keys to paint them.");
            }
            return;
        }
        let any = !self.keyboard.selected_keys.is_empty();
        if ui.add_enabled(any, egui::Button::new("Clear selection")).clicked() {
            self.keyboard.selected_keys.clear();
        }
    }

    fn brightness_controls(&mut self, ui: &mut egui::Ui) {
        ui.strong("Brightness");
        let form = &mut self.keyboard;
        let mut on = form.brightness > 0;
        let mut send = false;
        if ui.checkbox(&mut on, "Backlight on").changed() {
            if on {
                form.brightness = form.brightness_before_off;
            } else {
                form.brightness_before_off = form.brightness;
                form.brightness = 0;
            }
            send = true;
        }
        let slider = ui.add(egui::Slider::new(&mut form.brightness, 0..=HIGHEST_LEVEL));
        // While dragging too, so the keys follow the slider.
        send |= slider.changed();
        send |= wheel::adjust(ui, &slider, &mut form.brightness, 0, HIGHEST_LEVEL);
        if send {
            self.send(Cmd::KeyboardBrightness(self.keyboard.brightness));
        }
    }
}
