//! Effects, animations and saved lighting profiles on the Keyboard page.

use app_core::anim::Animation;
use app_core::reacts_to_keys;
use eframe::egui;

use crate::app::App;
use crate::messages::Cmd;
use crate::wheel;
use crate::widgets::{caption, released};

/// Effects run by the keyboard's own chip: the vendor app's names and order.
const EFFECTS: [&str; 9] = [
    "breathing", "wave", "reactive", "rainbow", "ripple", "raindrop", "marquee", "spark", "aurora",
];

/// A speed slider; true when the new value should be sent.
fn speed_slider(ui: &mut egui::Ui, speed: &mut u8) -> bool {
    let slider = ui.add(egui::Slider::new(speed, 1..=10).text("Speed"));
    let scrolled = wheel::adjust(ui, &slider, speed, 1, 10);
    released(&slider) || scrolled
}

impl App {
    pub(super) fn start_animation(&self, name: &str) {
        let form = &self.keyboard;
        self.send(Cmd::KeyboardAnimation(Some((name.to_string(), form.animation_speed, form.color))));
    }

    pub(super) fn animation_controls(&mut self, ui: &mut egui::Ui) {
        ui.strong("Animations");
        caption(ui, "Drawn by this app in your colour, while it is open.");
        ui.horizontal_wrapped(|ui| {
            for animation in Animation::ALL {
                let name = animation.name();
                let running = self.keyboard.active_animation == Some(name);
                if ui.selectable_label(running, name).clicked() {
                    // Clicking the running one stops it.
                    self.keyboard.active_animation = if running { None } else { Some(name) };
                    self.keyboard.active_effect = None;
                    match self.keyboard.active_animation {
                        Some(name) => self.start_animation(name),
                        None => self.send(Cmd::KeyboardAnimation(None)),
                    }
                }
            }
        });
        if speed_slider(ui, &mut self.keyboard.animation_speed)
            && let Some(name) = self.keyboard.active_animation {
                self.start_animation(name);
            }
    }

    pub(super) fn effect_controls(&mut self, ui: &mut egui::Ui) {
        ui.strong("Keyboard effects");
        caption(ui, "Run by the keyboard itself. Most ignore your colour.");
        let mut start = None;
        ui.horizontal_wrapped(|ui| {
            for name in EFFECTS {
                if ui.selectable_label(self.keyboard.active_effect == Some(name), name).clicked() {
                    start = Some(name);
                }
            }
        });
        if speed_slider(ui, &mut self.keyboard.effect_speed) {
            start = start.or(self.keyboard.active_effect);
        }
        if self.keyboard.active_effect.is_some_and(reacts_to_keys)
            && ui.checkbox(&mut self.keyboard.on_key_press, "React to my key presses").changed()
        {
            start = start.or(self.keyboard.active_effect);
        }
        if let Some(name) = start {
            self.keyboard.active_effect = Some(name);
            self.keyboard.active_animation = None;
            self.send(Cmd::KeyboardEffect(name.to_string(), self.keyboard.effect_speed, self.keyboard.on_key_press));
        }
    }

    pub(super) fn profile_controls(&mut self, ui: &mut egui::Ui) {
        ui.strong("Lighting profiles");
        ui.horizontal_wrapped(|ui| {
            for name in &self.view.profiles {
                if ui.button(name).clicked() {
                    self.send(Cmd::LoadProfile(name.clone()));
                }
            }
        });
        ui.horizontal(|ui| {
            let field = egui::TextEdit::singleline(&mut self.keyboard.profile_name).hint_text("Name");
            let entered = ui.add(field).lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
            let name = self.keyboard.profile_name.trim().to_string();
            let clicked = ui.add_enabled(!name.is_empty(), egui::Button::new("Save")).clicked();
            if (clicked || entered) && !name.is_empty() {
                self.send(Cmd::SaveProfile(name));
                self.keyboard.profile_name.clear();
            }
        });
    }
}
