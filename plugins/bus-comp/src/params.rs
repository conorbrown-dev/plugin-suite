//! The controls REAPER sees. Stepped choices (ratio, attack, release) copy the
//! fixed positions of the console original; the rest are smooth knobs.

use crate::engine::{Release as EngineRelease, SC_HPF_OFF_HZ};
use nih_plug::prelude::*;
use nih_plug_egui::EguiState;
use std::sync::Arc;
use suite_dsp::OversamplingFactor;

#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ratio {
    #[name = "1.5:1"]
    R1_5,
    #[name = "2:1"]
    R2,
    #[name = "4:1"]
    R4,
    #[name = "10:1"]
    R10,
}

impl Ratio {
    pub fn value(self) -> f32 {
        match self {
            Self::R1_5 => 1.5,
            Self::R2 => 2.0,
            Self::R4 => 4.0,
            Self::R10 => 10.0,
        }
    }
}

#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Attack {
    #[name = "0.1 ms"]
    A0_1,
    #[name = "0.3 ms"]
    A0_3,
    #[name = "1 ms"]
    A1,
    #[name = "3 ms"]
    A3,
    #[name = "10 ms"]
    A10,
    #[name = "30 ms"]
    A30,
}

impl Attack {
    pub fn ms(self) -> f32 {
        match self {
            Self::A0_1 => 0.1,
            Self::A0_3 => 0.3,
            Self::A1 => 1.0,
            Self::A3 => 3.0,
            Self::A10 => 10.0,
            Self::A30 => 30.0,
        }
    }
}

#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Release {
    #[name = "0.1 s"]
    R0_1,
    #[name = "0.3 s"]
    R0_3,
    #[name = "0.6 s"]
    R0_6,
    #[name = "1.2 s"]
    R1_2,
    #[name = "Auto"]
    Auto,
}

impl Release {
    pub fn to_engine(self) -> EngineRelease {
        match self {
            Self::R0_1 => EngineRelease::Manual { ms: 100.0 },
            Self::R0_3 => EngineRelease::Manual { ms: 300.0 },
            Self::R0_6 => EngineRelease::Manual { ms: 600.0 },
            Self::R1_2 => EngineRelease::Manual { ms: 1200.0 },
            Self::Auto => EngineRelease::Auto,
        }
    }
}

#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Oversampling {
    #[name = "Off"]
    Off,
    #[name = "2x"]
    X2,
    #[name = "4x"]
    X4,
}

impl Oversampling {
    pub fn to_engine(self) -> OversamplingFactor {
        match self {
            Self::Off => OversamplingFactor::Off,
            Self::X2 => OversamplingFactor::X2,
            Self::X4 => OversamplingFactor::X4,
        }
    }
}

#[derive(Params)]
pub struct BusCompParams {
    /// Window size, saved with the project.
    #[persist = "editor-state-2"]
    pub editor_state: Arc<EguiState>,

    /// Turns the whole signal up or down before anything else. Not part of
    /// the presets, because it depends on how loud your bus is, not the style.
    #[id = "input"]
    pub input: FloatParam,
    #[id = "threshold"]
    pub threshold: FloatParam,
    #[id = "ratio"]
    pub ratio: EnumParam<Ratio>,
    #[id = "attack"]
    pub attack: EnumParam<Attack>,
    #[id = "release"]
    pub release: EnumParam<Release>,
    #[id = "makeup"]
    pub makeup: FloatParam,
    #[id = "mix"]
    pub mix: FloatParam,
    #[id = "sc_hpf"]
    pub sc_hpf: FloatParam,
    #[id = "colour"]
    pub colour: FloatParam,
    #[id = "oversampling"]
    pub oversampling: EnumParam<Oversampling>,
}

impl Default for BusCompParams {
    fn default() -> Self {
        Self {
            editor_state: EguiState::from_size(440, 440),

            input: FloatParam::new("Input", 0.0, FloatRange::Linear { min: -24.0, max: 12.0 })
                .with_smoother(SmoothingStyle::Linear(20.0))
                .with_step_size(0.1)
                .with_unit(" dB"),

            threshold: FloatParam::new("Threshold", -12.0, FloatRange::Linear { min: -40.0, max: 0.0 })
                .with_smoother(SmoothingStyle::Linear(20.0))
                .with_step_size(0.1)
                .with_unit(" dB"),
            ratio: EnumParam::new("Ratio", Ratio::R4),
            attack: EnumParam::new("Attack", Attack::A10),
            release: EnumParam::new("Release", Release::Auto),
            makeup: FloatParam::new("Makeup", 0.0, FloatRange::Linear { min: 0.0, max: 20.0 })
                .with_smoother(SmoothingStyle::Linear(20.0))
                .with_step_size(0.1)
                .with_unit(" dB"),
            mix: FloatParam::new("Mix", 1.0, FloatRange::Linear { min: 0.0, max: 1.0 })
                .with_smoother(SmoothingStyle::Linear(20.0))
                .with_unit("%")
                .with_value_to_string(formatters::v2s_f32_percentage(0))
                .with_string_to_value(formatters::s2v_f32_percentage()),
            sc_hpf: FloatParam::new(
                "SC High-Pass",
                20.0,
                FloatRange::Skewed { min: 20.0, max: 500.0, factor: FloatRange::skew_factor(-1.5) },
            )
            .with_value_to_string(Arc::new(|hz| {
                if hz <= SC_HPF_OFF_HZ {
                    "Off".to_string()
                } else {
                    format!("{hz:.0} Hz")
                }
            }))
            .with_string_to_value(Arc::new(|s| {
                let t = s.trim().trim_end_matches("Hz").trim();
                if t.eq_ignore_ascii_case("off") {
                    Some(20.0)
                } else {
                    t.parse().ok()
                }
            })),
            colour: FloatParam::new("Colour", 0.2, FloatRange::Linear { min: 0.0, max: 1.0 })
                .with_smoother(SmoothingStyle::Linear(30.0))
                .with_unit("%")
                .with_value_to_string(formatters::v2s_f32_percentage(0))
                .with_string_to_value(formatters::s2v_f32_percentage()),
            oversampling: EnumParam::new("Oversampling", Oversampling::X2),
        }
    }
}
