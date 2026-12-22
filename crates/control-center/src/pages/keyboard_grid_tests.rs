//! Drives the real Keyboard page with pointer events; no hardware is touched.

use eframe::egui::{self, Event, PointerButton, Pos2, pos2};

use crate::app::App;
use crate::keyboard_stroke::ClickMode;
use crate::messages::Telemetry;

const SCREEN: (f32, f32) = (900.0, 700.0);

fn frame(context: &egui::Context, app: &mut App, events: Vec<Event>) {
    let screen = egui::Rect::from_min_size(Pos2::ZERO, egui::vec2(SCREEN.0, SCREEN.1));
    let input = egui::RawInput { screen_rect: Some(screen), events, ..Default::default() };
    let _ = context.run_ui(input, |ui| app.keyboard_page(ui));
}

fn button(at: Pos2, pressed: bool) -> Event {
    Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Default::default() }
}

/// Press and release within one frame, as a fast touchpad tap arrives.
fn tap(context: &egui::Context, app: &mut App, at: Pos2) {
    frame(context, app, vec![Event::PointerMoved(at)]);
    frame(context, app, vec![button(at, true), button(at, false)]);
    frame(context, app, Vec::new());
}

fn select_mode() -> (egui::Context, App) {
    let context = egui::Context::default();
    let mut app = App::preview(&context, Telemetry::default(), "Keyboard");
    app.keyboard.mode = ClickMode::Select;
    frame(&context, &mut app, Vec::new());
    (context, app)
}

/// The first point down the left part of the page that a tap selects a key at.
fn a_key(context: &egui::Context, app: &mut App) -> Pos2 {
    for step in 0..60 {
        let at = pos2(100.0, 40.0 + 6.0 * step as f32);
        tap(context, app, at);
        // The group buttons above the keys select several; a key selects one.
        let found = app.keyboard.selected_keys.len() == 1;
        app.keyboard.selected_keys.clear();
        if found {
            return at;
        }
    }
    panic!("no key answered a tap");
}

#[test]
fn a_tap_selects_one_key_and_a_second_tap_lets_it_go() {
    let (context, mut app) = select_mode();
    let key = a_key(&context, &mut app);
    tap(&context, &mut app, key);
    assert_eq!(app.keyboard.selected_keys.len(), 1);
    tap(&context, &mut app, key);
    assert!(app.keyboard.selected_keys.is_empty());
}

#[test]
fn a_drag_selects_every_key_it_crosses() {
    let (context, mut app) = select_mode();
    let start = a_key(&context, &mut app);
    frame(&context, &mut app, vec![Event::PointerMoved(start), button(start, true)]);
    for step in 1..12 {
        let at = start + egui::vec2(20.0 * step as f32, 0.0);
        frame(&context, &mut app, vec![Event::PointerMoved(at)]);
    }
    frame(&context, &mut app, vec![button(start, false)]);
    assert!(app.keyboard.selected_keys.len() >= 3, "{:?}", app.keyboard.selected_keys);
}

#[test]
fn a_drag_from_outside_the_keys_selects_nothing() {
    let (context, mut app) = select_mode();
    let key = a_key(&context, &mut app);
    let outside = pos2(key.x, SCREEN.1 - 5.0);
    frame(&context, &mut app, vec![Event::PointerMoved(outside), button(outside, true)]);
    frame(&context, &mut app, vec![Event::PointerMoved(key)]);
    frame(&context, &mut app, vec![button(key, false)]);
    assert!(app.keyboard.selected_keys.is_empty(), "{:?}", app.keyboard.selected_keys);
}

/// The keys a slow drag to the right selects, and the same drag done at once.
#[test]
fn a_fast_drag_misses_no_key() {
    let (context, mut app) = select_mode();
    let start = a_key(&context, &mut app);
    let end = start + egui::vec2(220.0, 0.0);
    frame(&context, &mut app, vec![Event::PointerMoved(start), button(start, true)]);
    for step in 1..=44 {
        frame(&context, &mut app, vec![Event::PointerMoved(start + egui::vec2(5.0 * step as f32, 0.0))]);
    }
    frame(&context, &mut app, vec![button(end, false)]);
    let slow = app.keyboard.selected_keys.clone();
    app.keyboard.selected_keys.clear();
    frame(&context, &mut app, vec![Event::PointerMoved(start), button(start, true)]);
    frame(&context, &mut app, vec![Event::PointerMoved(end)]);
    frame(&context, &mut app, vec![button(end, false)]);
    assert_eq!(app.keyboard.selected_keys, slow);
}

fn lit_with(app: &App, colour: (u8, u8, u8)) -> usize {
    app.board.lock().keyboard_colors.values().filter(|&&found| found == colour).count()
}

#[test]
fn a_painted_key_shows_its_colour_before_the_keyboard_answers() {
    let (context, mut app) = select_mode();
    let key = a_key(&context, &mut app);
    app.keyboard.mode = ClickMode::Paint;
    app.keyboard.color = [50, 20, 0];
    tap(&context, &mut app, key);
    assert!(lit_with(&app, (50, 20, 0)) >= 1);
}

#[test]
fn a_new_colour_reaches_the_selected_keys_without_a_button() {
    let (context, mut app) = select_mode();
    let key = a_key(&context, &mut app);
    tap(&context, &mut app, key);
    assert_eq!(lit_with(&app, (50, 20, 0)), 0);
    app.keyboard.color = [50, 20, 0];
    frame(&context, &mut app, Vec::new());
    assert!(lit_with(&app, (50, 20, 0)) >= 1);
}

#[test]
fn selecting_again_keeps_the_colours_already_given() {
    let (context, mut app) = select_mode();
    let first = a_key(&context, &mut app);
    let second = first + egui::vec2(150.0, 0.0);
    tap(&context, &mut app, first);
    app.keyboard.color = [50, 0, 0];
    frame(&context, &mut app, Vec::new());
    tap(&context, &mut app, second);
    app.keyboard.color = [0, 50, 0];
    frame(&context, &mut app, Vec::new());
    assert!(lit_with(&app, (50, 0, 0)) >= 1, "the first colour was overwritten");
    assert!(lit_with(&app, (0, 50, 0)) >= 1);
}

#[test]
fn a_new_colour_fills_the_keyboard_unless_it_is_only_the_brush() {
    let (context, mut app) = select_mode();
    app.keyboard.mode = ClickMode::Paint;
    app.keyboard.color = [50, 20, 0];
    frame(&context, &mut app, Vec::new());
    assert_eq!(lit_with(&app, (50, 20, 0)), app_config::rgb::TOTAL_ZONES as usize);
    app.keyboard.fill_all = false;
    app.keyboard.color = [0, 50, 0];
    frame(&context, &mut app, Vec::new());
    assert_eq!(lit_with(&app, (0, 50, 0)), 0);
}
