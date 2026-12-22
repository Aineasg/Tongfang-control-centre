//! One press-and-drag across the on-screen keyboard: what it does to each key.

use std::collections::HashSet;

use eframe::egui::{Pos2, Rect};

/// How far apart the pointer's path is tested, in points: far less than a key.
const SAMPLE_SPACING: f32 = 3.0;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ClickMode {
    /// The vendor app's way: left colours a key, right switches it off.
    #[default]
    Paint,
    /// Pick keys first, then colour them together.
    Select,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Action {
    Colour,
    Erase,
    Select,
    Deselect,
}

#[derive(Debug)]
pub(crate) struct Stroke {
    action: Action,
    visited: HashSet<&'static str>,
    /// Where the pointer was last seen, so the next movement starts there.
    last_point: Pos2,
}

impl Stroke {
    /// The first key decides what the whole stroke does.
    pub(crate) fn start(mode: ClickMode, right_button: bool, first_key_selected: bool, at: Pos2) -> Self {
        let action = match (mode, right_button) {
            (ClickMode::Paint, false) => Action::Colour,
            (ClickMode::Paint, true) => Action::Erase,
            (ClickMode::Select, false) if !first_key_selected => Action::Select,
            (ClickMode::Select, _) => Action::Deselect,
        };
        Self { action, visited: HashSet::new(), last_point: at }
    }

    pub(crate) fn action(&self) -> Action {
        self.action
    }

    /// Follows the pointer through `moves` and returns the keys newly crossed.
    /// The whole line is tested, so a fast drag skips none.
    pub(crate) fn follow(&mut self, moves: &[Pos2], keys: &[(&'static str, Rect)]) -> Vec<&'static str> {
        let mut crossed = Vec::new();
        for &next in moves {
            let samples = (self.last_point.distance(next) / SAMPLE_SPACING).ceil().max(1.0) as u32;
            for sample in 0..=samples {
                let point = self.last_point.lerp(next, sample as f32 / samples as f32);
                for &(key, area) in keys {
                    if area.contains(point) && self.visit(key).is_some() {
                        crossed.push(key);
                    }
                }
            }
            self.last_point = next;
        }
        crossed
    }

    /// What to do to `key` now; `None` when this stroke already did it.
    pub(crate) fn visit(&mut self, key: &'static str) -> Option<Action> {
        self.visited.insert(key).then_some(self.action)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn painting_colours_with_left_and_erases_with_right() {
        let mut left = Stroke::start(ClickMode::Paint, false, false, Pos2::ZERO);
        assert_eq!(left.visit("W"), Some(Action::Colour));
        assert_eq!(left.visit("W"), None, "once per stroke");
        assert_eq!(left.visit("A"), Some(Action::Colour));
        let mut right = Stroke::start(ClickMode::Paint, true, false, Pos2::ZERO);
        assert_eq!(right.visit("W"), Some(Action::Erase));
    }

    #[test]
    fn the_first_key_decides_between_selecting_and_deselecting() {
        let mut adding = Stroke::start(ClickMode::Select, false, false, Pos2::ZERO);
        assert_eq!(adding.visit("W"), Some(Action::Select));
        let mut removing = Stroke::start(ClickMode::Select, false, true, Pos2::ZERO);
        assert_eq!(removing.visit("W"), Some(Action::Deselect));
        let mut right = Stroke::start(ClickMode::Select, true, false, Pos2::ZERO);
        assert_eq!(right.visit("W"), Some(Action::Deselect));
    }
}
