//! The fan curve editor on the Custom page.

use app_config::limits::{EDITABLE_CURVE_STEPS, MINIMUM_HOTTEST_DUTY_PERCENT};
use eframe::egui;
use ec_hal::{CustomSettings, FanSide, FanTable};

use super::fan_graph;
use crate::curve_rules::set_duty;
use crate::widgets::caption;

const SLIDER_HEIGHT: f32 = 110.0;

/// Changes one point of one side's curve and keeps the curve valid.
fn change_point(draft: &mut CustomSettings, side: FanSide, step: usize, percent: u8) {
    let mut duties = [0u8; EDITABLE_CURVE_STEPS];
    for (index, duty) in duties.iter_mut().enumerate() {
        *duty = draft.table.duty_percent(side, index);
    }
    set_duty(&mut duties, step, percent, MINIMUM_HOTTEST_DUTY_PERCENT);
    // With one shared curve both fans get the same speeds.
    let sides: &[FanSide] = if draft.separate_fans { &[side] } else { &[FanSide::Cpu, FanSide::Gpu] };
    for &side in sides {
        for (index, &duty) in duties.iter().enumerate() {
            // Cannot fail: the step and percentage are in range.
            if let Err(error) = draft.table.set_duty_percent(side, index, duty) {
                log::error!("fan curve: {error}");
            }
        }
    }
}

/// One point of the curve: a slider, its speed and where it starts.
fn point(ui: &mut egui::Ui, table: &FanTable, side: FanSide, step: usize) -> Option<u8> {
    let mut percent = table.duty_percent(side, step);
    let lowest = if step == EDITABLE_CURVE_STEPS - 1 { MINIMUM_HOTTEST_DUTY_PERCENT } else { 0 };
    let slider = egui::Slider::new(&mut percent, lowest..=100).vertical().show_value(false);
    let changed = ui.add(slider).changed();
    ui.small(format!("{percent}%"));
    if step == 0 {
        ui.small("idle");
    } else {
        ui.small(format!("{}°", table.step_temperature(side, step)));
    }
    changed.then_some(percent)
}

fn curve_editor(ui: &mut egui::Ui, draft: &mut CustomSettings, side: FanSide, name: &str) {
    ui.strong(name);
    fan_graph::show(ui, &draft.table, side);
    let mut changed = None;
    ui.columns(EDITABLE_CURVE_STEPS, |columns| {
        for (step, column) in columns.iter_mut().enumerate() {
            // For a vertical slider this is its height.
            column.spacing_mut().slider_width = SLIDER_HEIGHT;
            column.vertical(|ui| {
                if let Some(percent) = point(ui, &draft.table, side, step) {
                    changed = Some((step, percent));
                }
            });
        }
    });
    if let Some((step, percent)) = changed {
        change_point(draft, side, step, percent);
    }
}

pub(super) fn show(ui: &mut egui::Ui, draft: &mut CustomSettings) {
    ui.checkbox(&mut draft.separate_fans, "Separate CPU and GPU curves");
    if draft.separate_fans {
        curve_editor(ui, draft, FanSide::Cpu, "CPU fan");
        ui.add_space(8.0);
        curve_editor(ui, draft, FanSide::Gpu, "GPU fan");
    } else {
        curve_editor(ui, draft, FanSide::Cpu, "Both fans (temperatures shown for the CPU)");
    }
    if draft.wants_fan_boost() {
        caption(ui, "100% at every temperature: both fans run at their true maximum (fan boost).");
    }
}
