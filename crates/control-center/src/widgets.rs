//! Small building blocks used by more than one page.

use eframe::egui::{self, Color32, RichText};

use crate::theme::{CARD, CARD_EDGE, HOT, INK, MUTED, OK, TRACK, VIOLET, WARN, color_from_keyboard};

/// The colours offered everywhere, in the keyboard's 0-50 range.
pub(crate) const PALETTE: [(&str, [u8; 3]); 12] = [
    ("Off", [0, 0, 0]), ("White", [50, 50, 50]), ("Red", [50, 0, 0]), ("Orange", [50, 25, 0]),
    ("Yellow", [50, 50, 0]), ("Green", [0, 50, 0]), ("Teal", [0, 50, 25]), ("Cyan", [0, 50, 50]),
    ("Blue", [0, 0, 50]), ("Violet", [35, 0, 50]), ("Purple", [50, 0, 50]), ("Pink", [50, 0, 25]),
];

pub(crate) fn card() -> egui::Frame {
    egui::Frame::NONE
        .fill(CARD)
        .corner_radius(12.0)
        .inner_margin(14.0)
        .stroke(egui::Stroke::new(1.0, CARD_EDGE))
}

pub(crate) fn title(ui: &mut egui::Ui, text: &str, explanation: &str) {
    ui.label(RichText::new(text).size(20.0).strong());
    caption(ui, explanation);
    ui.add_space(6.0);
}

pub(crate) fn caption(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).size(12.0).color(MUTED));
}

/// A card-like button for one of a few big choices. Returns true when clicked.
pub(crate) fn choice(ui: &mut egui::Ui, name: &str, detail: &str, selected: bool) -> bool {
    let mut text = egui::text::LayoutJob::default();
    text.append(name, 0.0, egui::TextFormat::simple(egui::FontId::proportional(18.0), INK));
    text.append(&format!("\n{detail}"), 0.0, egui::TextFormat::simple(egui::FontId::proportional(12.0), MUTED));
    let edge = if selected { egui::Stroke::new(2.0, VIOLET) } else { egui::Stroke::new(1.0, CARD_EDGE) };
    let fill = if selected { TRACK } else { CARD };
    let button = egui::Button::new(text)
        .fill(fill)
        .stroke(edge)
        .corner_radius(12.0)
        .min_size(egui::vec2(ui.available_width(), 72.0));
    ui.add(button).clicked()
}

/// A row of palette buttons; returns the one clicked.
pub(crate) fn swatches(ui: &mut egui::Ui, selected: Option<[u8; 3]>) -> Option<[u8; 3]> {
    let mut clicked = None;
    ui.horizontal_wrapped(|ui| {
        for (name, color) in PALETTE {
            let edge = if selected == Some(color) {
                egui::Stroke::new(2.0, Color32::WHITE)
            } else {
                egui::Stroke::new(1.0, Color32::from_gray(70))
            };
            let button = egui::Button::new("")
                .fill(color_from_keyboard(color))
                .stroke(edge)
                .corner_radius(6.0)
                .min_size(egui::vec2(26.0, 26.0));
            if ui.add(button).on_hover_text(name).clicked() {
                clicked = Some(color);
            }
        }
    });
    clicked
}

/// True once a slider has settled, so dragging does not send a command a frame.
pub(crate) fn released(response: &egui::Response) -> bool {
    response.drag_stopped() || (response.changed() && !response.dragged())
}

/// A filled dot when on, a ring when off. Drawn, as the font lacks the symbol.
pub(crate) fn status_dot(ui: &mut egui::Ui, on: bool) {
    let (area, _) = ui.allocate_exact_size(egui::vec2(12.0, 12.0), egui::Sense::hover());
    if on {
        ui.painter().circle_filled(area.center(), 5.0, OK);
    } else {
        ui.painter().circle_stroke(area.center(), 4.5, egui::Stroke::new(1.5, MUTED));
    }
}

/// Points along the dial's 270 degrees, open at the bottom, up to `fraction`.
fn dial_points(center: egui::Pos2, fraction: f32) -> Vec<egui::Pos2> {
    const SEGMENTS: u16 = 48;
    const RADIUS: f32 = 46.0;
    let mut points = Vec::new();
    for index in 0..=SEGMENTS {
        let along = f32::from(index) / f32::from(SEGMENTS);
        let angle = (135.0 + 270.0 * fraction * along).to_radians();
        points.push(center + RADIUS * egui::vec2(angle.cos(), angle.sin()));
    }
    points
}

/// A dial that turns amber, then red, as the value climbs.
/// How long a dial takes to move to a new reading.
const GLIDE_SECONDS: f32 = 0.4;

pub(crate) fn gauge(ui: &mut egui::Ui, value: Option<f32>, maximum: f32, unit: &str, label: &str) {
    let (area, _) = ui.allocate_exact_size(egui::vec2(132.0, 130.0), egui::Sense::hover());
    let id = egui::Id::new(("gauge", label));
    let value = value.map(|target| ui.ctx().animate_value_with_time(id, target, GLIDE_SECONDS));
    let painter = ui.painter();
    let center = egui::pos2(area.center().x, area.top() + 58.0);
    painter.add(egui::Shape::line(dial_points(center, 1.0), egui::Stroke::new(9.0, TRACK)));
    let fraction = value.map_or(0.0, |value| (value / maximum).clamp(0.0, 1.0));
    if fraction > 0.01 {
        let color = if fraction > 0.85 { HOT } else if fraction > 0.65 { WARN } else { VIOLET };
        painter.add(egui::Shape::line(dial_points(center, fraction), egui::Stroke::new(9.0, color)));
    }
    let text = value.map_or_else(|| "—".to_string(), |value| format!("{value:.0}{unit}"));
    let big = egui::FontId::proportional(20.0);
    painter.text(center, egui::Align2::CENTER_CENTER, text, big, INK);
    let small = egui::FontId::proportional(12.5);
    let below = egui::pos2(center.x, area.bottom() - 10.0);
    painter.text(below, egui::Align2::CENTER_CENTER, label, small, MUTED);
}
