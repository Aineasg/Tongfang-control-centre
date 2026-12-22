//! Draws a fan curve: speed (up) against temperature (across), as steps.

use app_config::limits::EDITABLE_CURVE_STEPS;
use eframe::egui;
use ec_hal::{FanSide, FanTable};

use crate::theme::{MUTED, TRACK, VIOLET};

const COLDEST: f32 = 30.0;
const HOTTEST: f32 = 100.0;
const HEIGHT: f32 = 150.0;

/// Where a temperature and speed land inside the graph.
fn place(area: egui::Rect, temperature: f32, percent: f32) -> egui::Pos2 {
    let across = ((temperature - COLDEST) / (HOTTEST - COLDEST)).clamp(0.0, 1.0);
    egui::pos2(area.left() + across * area.width(), area.bottom() - percent / 100.0 * area.height())
}

/// Corner points of the staircase, left to right.
fn staircase(area: egui::Rect, table: &FanTable, side: FanSide) -> Vec<egui::Pos2> {
    let mut points = Vec::new();
    let mut from = COLDEST;
    for step in 0..EDITABLE_CURVE_STEPS {
        let until = if step + 1 < EDITABLE_CURVE_STEPS {
            f32::from(table.step_temperature(side, step + 1))
        } else {
            HOTTEST
        };
        let percent = f32::from(table.duty_percent(side, step));
        points.push(place(area, from, percent));
        points.push(place(area, until, percent));
        from = until;
    }
    points
}

pub(crate) fn show(ui: &mut egui::Ui, table: &FanTable, side: FanSide) {
    let size = egui::vec2(ui.available_width(), HEIGHT);
    let (outer, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let area = outer.shrink2(egui::vec2(34.0, 14.0));
    let painter = ui.painter();
    let font = egui::FontId::proportional(10.0);
    for percent in [0.0, 50.0, 100.0] {
        let left = place(area, COLDEST, percent);
        let right = place(area, HOTTEST, percent);
        painter.line_segment([left, right], egui::Stroke::new(1.0, TRACK));
        let at = left - egui::vec2(6.0, 0.0);
        painter.text(at, egui::Align2::RIGHT_CENTER, format!("{percent:.0}%"), font.clone(), MUTED);
    }
    for degrees in [40.0, 60.0, 80.0, 100.0] {
        let at = place(area, degrees, 0.0) + egui::vec2(0.0, 9.0);
        painter.text(at, egui::Align2::CENTER_CENTER, format!("{degrees:.0}°"), font.clone(), MUTED);
    }
    painter.add(egui::Shape::line(staircase(area, table, side), egui::Stroke::new(2.5, VIOLET)));
}
