//! Colours, spacing and the colour conversions the pages share.

use eframe::egui::{self, Color32};

pub(crate) const VIOLET: Color32 = Color32::from_rgb(155, 123, 255);
const VIOLET_DEEP: Color32 = Color32::from_rgb(109, 40, 217);
pub(crate) const INK: Color32 = Color32::from_rgb(238, 234, 250);
pub(crate) const MUTED: Color32 = Color32::from_rgb(150, 143, 175);
pub(crate) const OK: Color32 = Color32::from_rgb(94, 234, 212);
pub(crate) const WARN: Color32 = Color32::from_rgb(251, 191, 119);
pub(crate) const HOT: Color32 = Color32::from_rgb(255, 122, 147);
const BACKGROUND: Color32 = Color32::from_rgb(16, 13, 26);
pub(crate) const CARD: Color32 = Color32::from_rgb(23, 18, 42);
pub(crate) const CARD_EDGE: Color32 = Color32::from_rgb(46, 38, 74);
pub(crate) const TRACK: Color32 = Color32::from_rgb(38, 31, 64);

fn widget_colors(visuals: &mut egui::Visuals) {
    let radius = egui::CornerRadius::same(8);
    let widgets = &mut visuals.widgets;
    widgets.noninteractive.bg_fill = Color32::from_rgb(29, 23, 51);
    widgets.inactive.bg_fill = TRACK;
    widgets.inactive.weak_bg_fill = Color32::from_rgb(33, 27, 56);
    widgets.hovered.bg_fill = Color32::from_rgb(58, 46, 96);
    widgets.hovered.weak_bg_fill = Color32::from_rgb(52, 41, 88);
    widgets.hovered.bg_stroke = egui::Stroke::new(1.0, VIOLET);
    widgets.active.bg_fill = VIOLET_DEEP;
    widgets.active.weak_bg_fill = VIOLET_DEEP;
    widgets.active.bg_stroke = egui::Stroke::new(1.0, VIOLET);
    for widget in [
        &mut widgets.noninteractive,
        &mut widgets.inactive,
        &mut widgets.hovered,
        &mut widgets.active,
        &mut widgets.open,
    ] {
        widget.corner_radius = radius;
    }
}

pub(crate) fn apply(context: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = BACKGROUND;
    visuals.window_fill = CARD;
    visuals.extreme_bg_color = Color32::from_rgb(12, 10, 20);
    visuals.override_text_color = Some(INK);
    visuals.hyperlink_color = VIOLET;
    visuals.selection.bg_fill = VIOLET_DEEP;
    visuals.selection.stroke = egui::Stroke::new(1.0, INK);
    widget_colors(&mut visuals);
    context.set_theme(egui::Theme::Dark);
    context.set_visuals_of(egui::Theme::Dark, visuals);

    let mut style = (*context.style_of(egui::Theme::Dark)).clone();
    style.spacing.item_spacing = egui::vec2(8.0, 8.0);
    style.spacing.button_padding = egui::vec2(12.0, 6.0);
    style.spacing.slider_width = 220.0;
    context.set_style_of(egui::Theme::Dark, style);
}

/// Keyboard colour (0-50 per channel) to screen colour (0-255).
pub(crate) fn color_from_keyboard([red, green, blue]: [u8; 3]) -> Color32 {
    let scale = |value: u8| ((f32::from(value) / 50.0) * 255.0).round().clamp(0.0, 255.0) as u8;
    Color32::from_rgb(scale(red), scale(green), scale(blue))
}

/// Black or white text, whichever reads on `background`.
pub(crate) fn contrast_on(background: Color32) -> Color32 {
    let brightness = 0.299 * f32::from(background.r())
        + 0.587 * f32::from(background.g())
        + 0.114 * f32::from(background.b());
    if brightness > 140.0 { Color32::BLACK } else { Color32::WHITE }
}
