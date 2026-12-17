//! Bus Comp: a console-style glue compressor for buses (bass, drums, mix).
//! The sound lives in [`engine`]; this file connects it to REAPER through nih-plug.

pub mod engine;
mod editor;
pub mod params;
pub mod presets;

use atomic_float::AtomicF32;
use engine::{BusCompEngine, Settings};
use nih_plug::prelude::*;
use params::BusCompParams;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use suite_dsp::util::gain_to_db;

/// How fast the level meters fall back after a peak.
const METER_FALL_MS: f32 = 300.0;

/// Readings shared between the audio thread and the window.
pub struct Meters {
    pub input_db: AtomicF32,
    pub output_db: AtomicF32,
    pub reduction_db: AtomicF32,
}

impl Default for Meters {
    fn default() -> Self {
        Self {
            input_db: AtomicF32::new(-120.0),
            output_db: AtomicF32::new(-120.0),
            reduction_db: AtomicF32::new(0.0),
        }
    }
}

pub struct BusComp {
    params: Arc<BusCompParams>,
    meters: Arc<Meters>,
    engine: Option<BusCompEngine>,
    meter_fall: f32,
    meter_in: f32,
    meter_out: f32,
    meter_gr: f32,
}

impl Default for BusComp {
    fn default() -> Self {
        Self {
            params: Arc::new(BusCompParams::default()),
            meters: Arc::new(Meters::default()),
            engine: None,
            meter_fall: 0.0,
            meter_in: 0.0,
            meter_out: 0.0,
            meter_gr: 0.0,
        }
    }
}

impl BusComp {
    /// Read every control (smoothed ones one step at a time) into engine settings.
    fn settings(&self) -> Settings {
        let p = &self.params;
        Settings {
            input_db: p.input.smoothed.next(),
            threshold_db: p.threshold.smoothed.next(),
            ratio: p.ratio.value().value(),
            attack_ms: p.attack.value().ms(),
            release: p.release.value().to_engine(),
            makeup_db: p.makeup.smoothed.next(),
            mix: p.mix.smoothed.next(),
            sc_hpf_hz: p.sc_hpf.value(),
            colour: p.colour.smoothed.next(),
            oversampling: p.oversampling.value().to_engine(),
        }
    }
}

impl Plugin for BusComp {
    const NAME: &'static str = "Bus Comp";
    const VENDOR: &'static str = "orangecastle";
    const URL: &'static str = "";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[
        AudioIOLayout {
            main_input_channels: NonZeroU32::new(2),
            main_output_channels: NonZeroU32::new(2),
            ..AudioIOLayout::const_default()
        },
        AudioIOLayout {
            main_input_channels: NonZeroU32::new(1),
            main_output_channels: NonZeroU32::new(1),
            ..AudioIOLayout::const_default()
        },
    ];

    const SAMPLE_ACCURATE_AUTOMATION: bool = true;

    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn editor(&mut self, _async_executor: AsyncExecutor<Self>) -> Option<Box<dyn Editor>> {
        editor::create(self.params.clone(), self.meters.clone())
    }

    fn initialize(
        &mut self,
        _audio_io_layout: &AudioIOLayout,
        buffer_config: &BufferConfig,
        context: &mut impl InitContext<Self>,
    ) -> bool {
        let sr = buffer_config.sample_rate;
        let mut engine = BusCompEngine::new(sr);
        engine.set(self.settings());
        context.set_latency_samples(engine.latency() as u32);
        self.engine = Some(engine);
        self.meter_fall = suite_dsp::util::time_coeff(METER_FALL_MS, sr);
        true
    }

    fn reset(&mut self) {
        if let Some(engine) = &mut self.engine {
            engine.reset();
        }
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let Some(mut engine) = self.engine.take() else {
            return ProcessStatus::Normal;
        };

        let latency_before = engine.latency();
        let metering = self.params.editor_state.is_open();
        let mut block_gr = 0.0f32;

        for mut channel_samples in buffer.iter_samples() {
            let settings = self.settings();
            engine.set(settings);
            // IN shows the level after the Input knob, which is what the
            // compressor actually hears.
            let input_gain = suite_dsp::util::db_to_gain(settings.input_db);

            let channels = channel_samples.len().min(2);
            let mut frame = [0.0f32; 2];
            let mut in_peak = 0.0f32;
            for ch in 0..channels {
                frame[ch] = *channel_samples.get_mut(ch).unwrap();
                in_peak = in_peak.max(frame[ch].abs() * input_gain);
            }

            let gr = engine.process_frame(&mut frame[..channels]);

            let mut out_peak = 0.0f32;
            for ch in 0..channels {
                *channel_samples.get_mut(ch).unwrap() = frame[ch];
                out_peak = out_peak.max(frame[ch].abs());
            }

            if metering {
                let fall = self.meter_fall;
                self.meter_in = if in_peak > self.meter_in { in_peak } else { self.meter_in * fall };
                self.meter_out = if out_peak > self.meter_out { out_peak } else { self.meter_out * fall };
                block_gr = block_gr.max(gr);
            }
        }

        if metering {
            // The reduction meter rises instantly and falls at the meter speed, so
            // short dips stay readable.
            self.meter_gr = if block_gr > self.meter_gr {
                block_gr
            } else {
                let n = buffer.samples() as i32;
                self.meter_gr * self.meter_fall.powi(n) + block_gr * (1.0 - self.meter_fall.powi(n))
            };
            self.meters.input_db.store(gain_to_db(self.meter_in), Ordering::Relaxed);
            self.meters.output_db.store(gain_to_db(self.meter_out), Ordering::Relaxed);
            self.meters.reduction_db.store(self.meter_gr, Ordering::Relaxed);
        }

        if engine.latency() != latency_before {
            context.set_latency_samples(engine.latency() as u32);
        }
        self.engine = Some(engine);
        ProcessStatus::Normal
    }
}

impl ClapPlugin for BusComp {
    const CLAP_ID: &'static str = "net.orangecastle.bus-comp";
    const CLAP_DESCRIPTION: Option<&'static str> = Some("Console-style glue compressor for buses");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] =
        &[ClapFeature::AudioEffect, ClapFeature::Stereo, ClapFeature::Mono, ClapFeature::Compressor];
}

impl Vst3Plugin for BusComp {
    const VST3_CLASS_ID: [u8; 16] = *b"OCBusCompressor1";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[Vst3SubCategory::Fx, Vst3SubCategory::Dynamics];
}

nih_export_clap!(BusComp);
nih_export_vst3!(BusComp);
