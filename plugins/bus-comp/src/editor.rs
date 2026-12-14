//! The plugin window: meters on top, controls underneath.

use crate::params::BusCompParams;
use crate::Meters;
use nih_plug::prelude::*;
use nih_plug_egui::egui::{self, RichText};
use nih_plug_egui::{create_egui_editor, widgets::ParamSlider};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use suite_ui::{MeterKind, TEXT_DIM};

pub fn create(params: Arc<BusCompParams>, meters: Arc<Meters>) -> Option<Box<dyn Editor>> {
    create_egui_editor(
        params.editor_state.clone(),
        (),
        |ctx, _| suite_ui::apply_theme(ctx),
        move |ctx, setter, _| {
            egui::CentralPanel::default().show(ctx, |ui| {
                suite_ui::title(ui, "BUS COMP", "console-style glue compressor");
                ui.add_space(8.0);

                let width = 300.0;
                suite_ui::meter(ui, "IN", meters.input_db.load(Ordering::Relaxed), MeterKind::Level { floor_db: -60.0 }, width);
                suite_ui::meter(ui, "GR", meters.reduction_db.load(Ordering::Relaxed), MeterKind::Reduction { max_db: 20.0 }, width);
                suite_ui::meter(ui, "OUT", meters.output_db.load(Ordering::Relaxed), MeterKind::Level { floor_db: -60.0 }, width);
                ui.add_space(10.0);

                egui::Grid::new("controls").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                    let row = |ui: &mut egui::Ui, label: &str| {
                        ui.label(RichText::new(label).color(TEXT_DIM));
                    };
                    row(ui, "Threshold");
                    ui.add(ParamSlider::for_param(&params.threshold, setter).with_width(260.0));
                    ui.end_row();
                    row(ui, "Ratio");
                    ui.add(ParamSlider::for_param(&params.ratio, setter).with_width(260.0));
                    ui.end_row();
                    row(ui, "Attack");
                    ui.add(ParamSlider::for_param(&params.attack, setter).with_width(260.0));
                    ui.end_row();
                    row(ui, "Release");
                    ui.add(ParamSlider::for_param(&params.release, setter).with_width(260.0));
                    ui.end_row();
                    row(ui, "Makeup");
                    ui.add(ParamSlider::for_param(&params.makeup, setter).with_width(260.0));
                    ui.end_row();
                    row(ui, "Mix");
                    ui.add(ParamSlider::for_param(&params.mix, setter).with_width(260.0));
                    ui.end_row();
                    row(ui, "SC High-Pass");
                    ui.add(ParamSlider::for_param(&params.sc_hpf, setter).with_width(260.0));
                    ui.end_row();
                    row(ui, "Colour");
                    ui.add(ParamSlider::for_param(&params.colour, setter).with_width(260.0));
                    ui.end_row();
                    row(ui, "Oversampling");
                    ui.add(ParamSlider::for_param(&params.oversampling, setter).with_width(260.0));
                    ui.end_row();
                });

                ui.add_space(6.0);
                ui.label(RichText::new("Double-click a control to reset it. Ctrl+drag for fine moves.").color(TEXT_DIM).size(11.0));
            });
        },
    )
}
