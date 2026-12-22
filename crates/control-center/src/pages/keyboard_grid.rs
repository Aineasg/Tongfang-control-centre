//! The on-screen keyboard. Each key shows the colour it is lit with; press and
//! drag to paint or select.

use app_config::keyboard::{LayoutKey, key_map, keyboard_layout, sectors};
use eframe::egui::{self, Color32, Pos2, Rect, RichText};

use crate::app::App;
use crate::keyboard_stroke::{Action, ClickMode, Stroke};
use crate::messages::Cmd;
use crate::theme::{INK, MUTED, color_from_keyboard, contrast_on};
use crate::widgets::caption;

const KEY_GROUPS: [&str; 7] = ["wasd", "arrows", "function", "numpad", "numbers", "letters", "modifiers"];
const SMALLEST_UNIT: f32 = 16.0;
const LARGEST_UNIT: f32 = 44.0;
const GAP: f32 = 3.0;

/// Size of a 1-unit key that makes the widest row fit in `available` points.
fn key_unit(available: f32) -> f32 {
    let mut widest: f32 = 1.0;
    for (_, keys) in keyboard_layout() {
        widest = widest.max(keys.iter().map(|key| key.width).sum());
    }
    // Spacers add a gap each on top of their width.
    ((available - 4.0 * GAP) / widest).clamp(SMALLEST_UNIT, LARGEST_UNIT)
}

/// Where this frame drew each key that has a light.
#[derive(Default)]
struct KeyAreas {
    areas: Vec<(&'static str, Rect)>,
    under_pointer: Option<&'static str>,
}

impl KeyAreas {
    fn note(&mut self, ui: &egui::Ui, name: &'static str, response: &egui::Response) {
        if !key_map().contains_key(name) {
            return;
        }
        if response.contains_pointer() {
            self.under_pointer = Some(name);
        }
        // Only the visible part: a key scrolled away cannot be painted.
        self.areas.push((name, response.rect.intersect(ui.clip_rect())));
    }
}

/// Every place the pointer passed this frame, ending where it is now.
fn pointer_moves(ui: &egui::Ui, now_at: Pos2) -> Vec<Pos2> {
    let mut moves = Vec::new();
    ui.input(|input| {
        for event in &input.events {
            if let egui::Event::PointerMoved(point) = event {
                moves.push(*point);
            }
        }
    });
    moves.push(now_at);
    moves
}

impl App {
    pub(crate) fn keyboard_grid(&mut self, ui: &mut egui::Ui) {
        self.click_mode(ui);
        self.quick_select(ui);
        if let Some(note) = &self.view.keyboard_note {
            caption(ui, note);
        }
        ui.add_space(6.0);

        let unit = key_unit(ui.available_width());
        let mut keys = KeyAreas::default();
        let drawn = ui.scope(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(GAP, GAP);
            // The page's roomy button padding would widen the small keys.
            ui.spacing_mut().button_padding = egui::vec2(0.0, 0.0);
            for (_, row) in keyboard_layout() {
                ui.horizontal(|ui| {
                    for key in row {
                        if key.key_name.is_empty() {
                            ui.add_space(key.width * unit);
                        } else {
                            let response = self.key_button(ui, key, unit);
                            keys.note(ui, key.key_name, &response);
                        }
                    }
                });
            }
        });
        self.follow_stroke(ui, drawn.response.rect, &keys);
    }

    fn click_mode(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            let mode = &mut self.keyboard.mode;
            ui.selectable_value(mode, ClickMode::Paint, "Paint");
            ui.selectable_value(mode, ClickMode::Select, "Select");
            let (area, _) = ui.allocate_exact_size(egui::vec2(22.0, 12.0), egui::Sense::hover());
            ui.painter().rect_filled(area, 3.0, color_from_keyboard(self.keyboard.color));
            let help = match self.keyboard.mode {
                ClickMode::Paint => "Click or drag to colour keys; right-click switches them off.".to_string(),
                ClickMode::Select => format!(
                    "{} keys selected, then pick their colour. Ctrl+A selects all, Esc clears.",
                    self.keyboard.selected_keys.len()
                ),
            };
            caption(ui, &help);
        });
    }

    /// Paints a whole group, or selects it (again to clear it).
    fn quick_select(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            caption(ui, "Whole group:");
            for name in KEY_GROUPS {
                let button = ui.small_button(name);
                let Some(keys) = sectors().get(name) else { continue };
                if self.keyboard.mode == ClickMode::Paint {
                    if button.clicked() {
                        self.paint(keys, self.keyboard.color);
                    } else if button.secondary_clicked() {
                        self.paint(keys, [0, 0, 0]);
                    }
                } else if button.clicked() {
                    self.keyboard.begin_new_selection();
                    let selected = &mut self.keyboard.selected_keys;
                    if keys.iter().all(|key| selected.contains(*key)) {
                        selected.retain(|key| !keys.contains(key));
                    } else {
                        selected.extend(keys.iter().copied());
                    }
                }
            }
        });
    }

    /// Sends the colour and shows it on screen at once.
    fn paint(&mut self, keys: &[&'static str], color: [u8; 3]) {
        self.keyboard.stop_showing_running();
        let zones = crate::pages::keyboard::zones_of(keys.iter().copied(), color);
        self.view.keyboard_frame = None;
        self.board.lock().keyboard_frame = None;
        for &(zone, red, green, blue) in &zones {
            self.view.keyboard_colors.insert(zone, (red, green, blue));
            self.board.lock().keyboard_colors.insert(zone, (red, green, blue));
        }
        self.send(Cmd::KeyboardZones(zones));
    }

    /// Every key at once, shown on screen before the keyboard answers.
    pub(super) fn fill_all_keys(&mut self) {
        self.keyboard.stop_showing_running();
        let [red, green, blue] = self.keyboard.color;
        self.view.keyboard_frame = None;
        let mut board = self.board.lock();
        board.keyboard_frame = None;
        for zone in 0..app_config::rgb::TOTAL_ZONES {
            self.view.keyboard_colors.insert(zone, (red, green, blue));
            board.keyboard_colors.insert(zone, (red, green, blue));
        }
        drop(board);
        self.send(Cmd::KeyboardFill(red, green, blue));
    }

    pub(super) fn colour_selected(&mut self) {
        if self.keyboard.mode != ClickMode::Select || self.keyboard.selected_keys.is_empty() {
            return;
        }
        let keys: Vec<&'static str> = self.keyboard.selected_keys.iter().copied().collect();
        self.paint(&keys, self.keyboard.color);
        self.keyboard.selection_coloured = true;
    }

    /// The colour of a key's light as it is now, `None` when it is dark.
    fn lit_colour(&self, zone: u32) -> Option<Color32> {
        if self.view.keyboard_brightness == 0 && !self.view.keyboard_colors.is_empty() {
            return None;
        }
        let colour = match &self.view.keyboard_frame {
            Some(frame) => {
                let &(red, green, blue) = frame.get(app_config::keyboard::zone_to_rc().get(&zone)?)?;
                Color32::from_rgb(red, green, blue)
            }
            None => {
                let &(red, green, blue) = self.view.keyboard_colors.get(&zone)?;
                color_from_keyboard([red, green, blue])
            }
        };
        (colour != Color32::BLACK).then_some(colour)
    }

    /// Draws one key.
    fn key_button(&self, ui: &mut egui::Ui, key: &LayoutKey, unit: f32) -> egui::Response {
        let zone = key_map().get(key.key_name).copied();
        let lit = zone.and_then(|zone| self.lit_colour(zone));
        let (fill, text_color) = match (lit, zone) {
            (Some(fill), _) => (fill, contrast_on(fill)),
            (None, Some(_)) => (Color32::from_gray(30), Color32::from_gray(185)),
            (None, None) => (Color32::from_gray(24), MUTED),
        };
        // An outline, so the key's real colour stays visible.
        let edge = if self.keyboard.selected_keys.contains(key.key_name) {
            egui::Stroke::new(2.0, INK)
        } else {
            egui::Stroke::new(1.0, Color32::from_gray(55))
        };
        let label = RichText::new(key.label).size((unit * 0.3).clamp(7.0, 12.0)).color(text_color);
        let size = egui::vec2(key.width * unit - GAP, (unit * 0.9).min(34.0));
        // Sensing drags stops the page from scrolling while you paint.
        let button = egui::Button::new(label)
            .fill(fill)
            .stroke(edge)
            .corner_radius(4.0)
            .sense(egui::Sense::click_and_drag());
        let response = ui.add_sized(size, button);
        if zone.is_none() {
            return response.on_hover_text("No light behind this key on this laptop");
        }
        response
    }

    /// Starts, continues and ends a drag across the keys.
    fn follow_stroke(&mut self, ui: &egui::Ui, keys_area: egui::Rect, keys: &KeyAreas) {
        // A quick tap can press and release within one frame, so clicks count too.
        let (left, right, pressed_at, now_at) = ui.input(|input| {
            let pointer = &input.pointer;
            (
                pointer.primary_down() || pointer.primary_clicked(),
                pointer.secondary_down() || pointer.secondary_clicked(),
                pointer.press_origin().or(pointer.interact_pos()),
                pointer.interact_pos(),
            )
        });
        // Before the positions: the pointer may have left the window on release.
        if !left && !right {
            self.keyboard.stroke = None;
            return;
        }
        let (Some(pressed_at), Some(now_at)) = (pressed_at, now_at) else { return };
        // A drag that began elsewhere, such as on a slider, paints nothing.
        if !keys_area.contains(pressed_at) {
            return;
        }
        let moves = match &self.keyboard.stroke {
            Some(_) => pointer_moves(ui, now_at),
            None => {
                // Starts on a key the pointer really reaches, not one under a pop-up.
                let Some(first) = keys.under_pointer else { return };
                if self.keyboard.mode == ClickMode::Select {
                    self.keyboard.begin_new_selection();
                }
                let selected = self.keyboard.selected_keys.contains(first);
                self.keyboard.stroke = Some(Stroke::start(self.keyboard.mode, right, selected, pressed_at));
                // Movement earlier in this frame happened before the press.
                vec![now_at]
            }
        };
        self.continue_stroke(&moves, &keys.areas);
        if ui.input(|input| !input.pointer.any_down()) {
            self.keyboard.stroke = None;
        }
    }

    fn continue_stroke(&mut self, moves: &[Pos2], areas: &[(&'static str, Rect)]) {
        let Some(stroke) = self.keyboard.stroke.as_mut() else { return };
        let action = stroke.action();
        let crossed = stroke.follow(moves, areas);
        if crossed.is_empty() {
            return;
        }
        match action {
            Action::Colour => self.paint(&crossed, self.keyboard.color),
            Action::Erase => self.paint(&crossed, [0, 0, 0]),
            Action::Select => self.keyboard.selected_keys.extend(crossed),
            Action::Deselect => {
                for key in crossed {
                    self.keyboard.selected_keys.remove(key);
                }
            }
        }
    }

    /// Ctrl+A and Esc, unless a text field is being typed in.
    pub(crate) fn keyboard_shortcuts(&mut self, ui: &egui::Ui) {
        if self.keyboard.mode != ClickMode::Select || ui.ctx().egui_wants_keyboard_input() {
            return;
        }
        let (all, clear) = ui.input(|input| {
            (input.modifiers.command && input.key_pressed(egui::Key::A), input.key_pressed(egui::Key::Escape))
        });
        if all {
            self.keyboard.selection_coloured = false;
            self.keyboard.selected_keys.extend(key_map().keys().copied());
        }
        if clear {
            self.keyboard.selected_keys.clear();
        }
    }
}

#[cfg(test)]
#[path = "keyboard_grid_tests.rs"]
mod tests;
