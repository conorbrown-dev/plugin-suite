//! Shared look and widgets for the plugin suite's windows, so every plugin
//! looks like part of one set.

use nih_plug_egui::egui::{self, Color32, CornerRadius, Rect, Sense, Stroke, Ui, Vec2, Visuals};

/// The orangecastle accent orange.
pub const ORANGE: Color32 = Color32::from_rgb(0xff, 0x91, 0x38);
/// A deeper orange for pressed controls and the gain-reduction bar.
pub const ORANGE_DEEP: Color32 = Color32::from_rgb(0xcf, 0x4e, 0x11);
pub const BACKGROUND: Color32 = Color32::from_rgb(0x17, 0x17, 0x1a);
pub const PANEL: Color32 = Color32::from_rgb(0x22, 0x22, 0x27);
pub const TEXT: Color32 = Color32::from_rgb(0xe8, 0xe6, 0xe3);
pub const TEXT_DIM: Color32 = Color32::from_rgb(0x9a, 0x97, 0x92);
pub const METER_GREEN: Color32 = Color32::from_rgb(0x6c, 0xc4, 0x7a);
pub const METER_HOT: Color32 = Color32::from_rgb(0xe5, 0x4b, 0x4b);

/// Apply the suite's dark theme with orange accents. Call once per frame
/// (it's cheap) at the top of the editor's update function.
pub fn apply_theme(ctx: &egui::Context) {
    let mut visuals = Visuals::dark();
    visuals.panel_fill = BACKGROUND;
    visuals.window_fill = BACKGROUND;
    visuals.extreme_bg_color = PANEL;
    visuals.override_text_color = Some(TEXT);
    visuals.selection.bg_fill = ORANGE_DEEP;
    visuals.selection.stroke = Stroke::new(1.0_f32, ORANGE);
    visuals.hyperlink_color = ORANGE;
    visuals.widgets.inactive.bg_fill = PANEL;
    visuals.widgets.inactive.weak_bg_fill = PANEL;
    visuals.widgets.hovered.bg_fill = ORANGE_DEEP;
    visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(0x33, 0x2a, 0x24);
    visuals.widgets.active.bg_fill = ORANGE;
    visuals.widgets.active.weak_bg_fill = ORANGE_DEEP;
    ctx.set_visuals(visuals);
}

/// A plugin's title line: its name in orange and a short dim subtitle.
pub fn title(ui: &mut Ui, name: &str, subtitle: &str) {
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(name).color(ORANGE).size(20.0).strong());
        ui.label(egui::RichText::new(subtitle).color(TEXT_DIM).size(12.0));
    });
}

/// Which way a meter bar grows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MeterKind {
    /// A level meter: grows left to right, from `floor_db` up to 0 dBFS.
    Level { floor_db: f32 },
    /// A gain-reduction meter: grows right to left, from 0 dB down to `max_db` of reduction.
    Reduction { max_db: f32 },
}

/// Draw one horizontal meter row with a label on the left and the reading on the right.
pub fn meter(ui: &mut Ui, label: &str, value_db: f32, kind: MeterKind, width: f32) {
    ui.horizontal(|ui| {
        ui.add_sized([34.0, 16.0], egui::Label::new(egui::RichText::new(label).color(TEXT_DIM).size(11.0)));
        let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 14.0), Sense::hover());
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, CornerRadius::same(3), PANEL);

        let (fraction, colour, text) = match kind {
            MeterKind::Level { floor_db } => {
                let f = ((value_db - floor_db) / -floor_db).clamp(0.0, 1.0);
                let c = if value_db > -0.5 { METER_HOT } else { METER_GREEN };
                let t = if value_db <= floor_db { "-inf".to_string() } else { format!("{value_db:.1}") };
                (f, c, t)
            }
            MeterKind::Reduction { max_db } => {
                let f = (value_db / max_db).clamp(0.0, 1.0);
                (f, ORANGE, format!("-{value_db:.1}"))
            }
        };

        let bar = match kind {
            MeterKind::Level { .. } => Rect::from_min_max(rect.min, egui::pos2(rect.min.x + rect.width() * fraction, rect.max.y)),
            MeterKind::Reduction { .. } => Rect::from_min_max(egui::pos2(rect.max.x - rect.width() * fraction, rect.min.y), rect.max),
        };
        if fraction > 0.0 {
            painter.rect_filled(bar, CornerRadius::same(3), colour);
        }

        ui.add_sized([44.0, 16.0], egui::Label::new(egui::RichText::new(text).color(TEXT).size(11.0).monospace()));
    });
}
