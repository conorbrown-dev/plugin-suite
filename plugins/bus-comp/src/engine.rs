//! The bus compressor's sound, with no plugin framework code, so it can be
//! tested and rendered offline exactly as it runs inside REAPER.
//!
//! Signal path, in order:
//! 0. Input: the whole signal is turned up or down first, so a bus that comes
//!    in too hot (or too quiet) can be brought to the level the settings and
//!    presets expect.
//! 1. Listen: a copy of the input goes through the sidechain high-pass, so deep
//!    bass and kick don't drive the compression. Left and right are listened to
//!    together (the louder side wins), so the stereo image never shifts.
//! 2. Decide: the gain computer turns that level into "how many dB to turn down".
//! 3. Smooth: attack and release (or Auto) shape how fast that decision moves.
//! 4. Apply: the signal is turned down by that amount, then makeup gain is added.
//! 5. Colour: optional analog-style saturation, run oversampled.
//! 6. Mix: blends the untouched signal back in, delayed to stay lined up.

use suite_dsp::util::{db_to_gain, gain_to_db};
use suite_dsp::{AutoReleaseSmoother, Biquad, Colour, DelayLine, GainComputer, GainSmoother, Oversampler, OversamplingFactor};

/// The knee is fixed and fairly firm, like the console original.
pub const KNEE_DB: f32 = 2.0;
/// The sidechain high-pass counts as off at or below this frequency.
pub const SC_HPF_OFF_HZ: f32 = 20.5;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Release {
    Manual { ms: f32 },
    Auto,
}

/// Every setting the engine needs, in plain units.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    /// Level change applied before anything else, in dB.
    pub input_db: f32,
    pub threshold_db: f32,
    pub ratio: f32,
    pub attack_ms: f32,
    pub release: Release,
    pub makeup_db: f32,
    /// 0 = only the untouched signal, 1 = only the compressed signal.
    pub mix: f32,
    pub sc_hpf_hz: f32,
    /// 0 = clean, 1 = heavy.
    pub colour: f32,
    pub oversampling: OversamplingFactor,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            input_db: 0.0,
            threshold_db: -12.0,
            ratio: 4.0,
            attack_ms: 10.0,
            release: Release::Auto,
            makeup_db: 0.0,
            mix: 1.0,
            sc_hpf_hz: 20.0,
            colour: 0.2,
            oversampling: OversamplingFactor::X2,
        }
    }
}

pub struct BusCompEngine {
    sample_rate: f32,
    settings: Settings,
    computer: GainComputer,
    manual: GainSmoother,
    auto: AutoReleaseSmoother,
    sc_hpf: [Biquad; 2],
    oversamplers: [Oversampler; 2],
    colour: [Colour; 2],
    dry_delay: [DelayLine; 2],
    makeup_gain: f32,
    input_gain: f32,
}

impl BusCompEngine {
    /// Allocates everything, so call it outside the audio thread.
    pub fn new(sample_rate: f32) -> Self {
        let max = OversamplingFactor::max_latency();
        let mut engine = Self {
            sample_rate,
            settings: Settings::default(),
            computer: GainComputer::new(-12.0, 4.0, KNEE_DB),
            manual: GainSmoother::default(),
            auto: AutoReleaseSmoother::default(),
            sc_hpf: [Biquad::identity(); 2],
            oversamplers: [Oversampler::new(), Oversampler::new()],
            colour: [Colour::new(sample_rate); 2],
            dry_delay: [DelayLine::with_capacity(max), DelayLine::with_capacity(max)],
            makeup_gain: 1.0,
            input_gain: 1.0,
        };
        engine.apply_all(Settings::default());
        engine
    }

    pub fn sample_rate(&self) -> f32 {
        self.sample_rate
    }

    /// Delay the engine adds, in samples, which the plugin reports to REAPER.
    pub fn latency(&self) -> usize {
        self.settings.oversampling.latency()
    }

    pub fn settings(&self) -> Settings {
        self.settings
    }

    /// Update every setting, doing only the work for the ones that changed.
    pub fn set(&mut self, new: Settings) {
        let old = self.settings;
        if new == old {
            return;
        }
        if new.threshold_db != old.threshold_db || new.ratio != old.ratio {
            self.computer = GainComputer::new(new.threshold_db, new.ratio, KNEE_DB);
        }
        if new.attack_ms != old.attack_ms || new.release != old.release {
            self.set_ballistics(new.attack_ms, new.release);
        }
        if new.makeup_db != old.makeup_db {
            self.makeup_gain = db_to_gain(new.makeup_db);
        }
        if new.input_db != old.input_db {
            self.input_gain = db_to_gain(new.input_db);
        }
        if new.sc_hpf_hz != old.sc_hpf_hz {
            self.set_sc_hpf(new.sc_hpf_hz);
        }
        if new.oversampling != old.oversampling {
            self.set_oversampling(new.oversampling);
        }
        if new.colour != old.colour {
            self.colour.iter_mut().for_each(|c| c.set_amount(new.colour));
        }
        self.settings = new;
    }

    fn apply_all(&mut self, s: Settings) {
        self.computer = GainComputer::new(s.threshold_db, s.ratio, KNEE_DB);
        self.set_ballistics(s.attack_ms, s.release);
        self.makeup_gain = db_to_gain(s.makeup_db);
        self.input_gain = db_to_gain(s.input_db);
        self.set_sc_hpf(s.sc_hpf_hz);
        self.set_oversampling(s.oversampling);
        self.colour.iter_mut().for_each(|c| c.set_amount(s.colour));
        self.settings = s;
    }

    fn set_ballistics(&mut self, attack_ms: f32, release: Release) {
        match release {
            Release::Manual { ms } => self.manual.set_times(attack_ms, ms, self.sample_rate),
            Release::Auto => self.auto.set_attack(attack_ms, self.sample_rate),
        }
        // Switching modes hands over the current amount of reduction so it doesn't jump.
        if release != self.settings.release {
            self.manual.reset();
            self.auto.reset();
        }
    }

    fn set_sc_hpf(&mut self, hz: f32) {
        let q = std::f32::consts::FRAC_1_SQRT_2;
        for f in &mut self.sc_hpf {
            if hz <= SC_HPF_OFF_HZ {
                *f = Biquad::identity();
            } else {
                f.set_highpass(hz, q, self.sample_rate);
            }
        }
    }

    fn set_oversampling(&mut self, factor: OversamplingFactor) {
        let internal_rate = self.sample_rate * factor.multiplier() as f32;
        for ch in 0..2 {
            self.oversamplers[ch].set_factor(factor);
            self.colour[ch].set_sample_rate(internal_rate);
            self.colour[ch].reset();
            self.dry_delay[ch].set_delay(factor.latency());
        }
    }

    /// Forget all sound held inside (when playback restarts).
    pub fn reset(&mut self) {
        self.manual.reset();
        self.auto.reset();
        for ch in 0..2 {
            self.sc_hpf[ch].reset();
            self.oversamplers[ch].reset();
            self.colour[ch].reset();
            self.dry_delay[ch].reset();
        }
    }

    /// Process one moment of audio. `frame` holds one sample per channel (1 or 2).
    /// Returns the gain reduction applied, in dB (zero or positive).
    #[inline]
    pub fn process_frame(&mut self, frame: &mut [f32]) -> f32 {
        let channels = frame.len().min(2);

        // 0. Input trim, before everything (the dry path in Mix included).
        for s in frame.iter_mut().take(channels) {
            *s *= self.input_gain;
        }

        // 1. Listen (sidechain high-pass, stereo linked).
        let mut level = 0.0f32;
        for ch in 0..channels {
            level = level.max(self.sc_hpf[ch].process(frame[ch]).abs());
        }

        // 2. Decide. 3. Smooth.
        let target = self.computer.reduction_db(gain_to_db(level));
        let reduction = match self.settings.release {
            Release::Manual { .. } => self.manual.process(target),
            Release::Auto => self.auto.process(target),
        };

        // 4. Apply, 5. Colour, 6. Mix.
        let gain = db_to_gain(-reduction) * self.makeup_gain;
        let mix = self.settings.mix;
        for ch in 0..channels {
            let dry = frame[ch];
            let colour = &mut self.colour[ch];
            let wet = self.oversamplers[ch].process(dry * gain, |s| colour.process(s));
            let dry = self.dry_delay[ch].process(dry);
            frame[ch] = dry + mix * (wet - dry);
        }
        reduction
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::PI;

    const SR: f32 = 48_000.0;

    fn sine(freq: f32, amp: f32, len: usize) -> Vec<f32> {
        (0..len).map(|i| amp * (2.0 * PI * freq * i as f32 / SR).sin()).collect()
    }

    fn run_mono(engine: &mut BusCompEngine, input: &[f32]) -> (Vec<f32>, Vec<f32>) {
        let mut out = Vec::with_capacity(input.len());
        let mut gr = Vec::with_capacity(input.len());
        for &x in input {
            let mut f = [x];
            gr.push(engine.process_frame(&mut f));
            out.push(f[0]);
        }
        (out, gr)
    }

    fn peak(xs: &[f32]) -> f32 {
        xs.iter().fold(0.0f32, |m, v| m.max(v.abs()))
    }

    fn clean(mut s: Settings) -> Settings {
        s.colour = 0.0;
        s
    }

    #[test]
    fn quiet_signal_passes_untouched_apart_from_latency() {
        let s = clean(Settings { threshold_db: -6.0, ..Settings::default() });
        let mut e = BusCompEngine::new(SR);
        e.set(s);
        let input = sine(440.0, 0.1, 9600); // -20 dBFS, well under -6 dB
        let (out, gr) = run_mono(&mut e, &input);
        let lat = e.latency();
        assert_eq!(peak(&gr), 0.0);
        for i in 2000..9600 {
            assert!((out[i] - input[i - lat]).abs() < 1e-3, "sample {i}");
        }
    }

    #[test]
    fn steady_compression_matches_the_ratio() {
        // A -6 dBFS sine peaks 14 dB over a -20 dB threshold; at 4:1 that's
        // 10.5 dB of reduction once it settles (knee doesn't reach that far).
        let s = clean(Settings {
            threshold_db: -20.0,
            ratio: 4.0,
            attack_ms: 0.1,
            release: Release::Manual { ms: 1200.0 },
            oversampling: OversamplingFactor::Off,
            ..Settings::default()
        });
        let mut e = BusCompEngine::new(SR);
        e.set(s);
        let (out, gr) = run_mono(&mut e, &sine(100.0, 0.5, SR as usize * 2));
        let settled = &gr[SR as usize..];
        let max_gr = peak(settled);
        assert!((max_gr - 10.5).abs() < 0.3, "max GR {max_gr}");
        let out_peak_db = gain_to_db(peak(&out[SR as usize..]));
        assert!((out_peak_db - (-6.0 - 10.5)).abs() < 0.6, "out peak {out_peak_db}");
    }

    #[test]
    fn parallel_mix_lines_up_with_no_comb_filtering() {
        // With compression and colour off, 50% mix must equal the input delayed,
        // at every oversampling setting. If the dry path weren't delayed to
        // match, high frequencies would partly cancel.
        for os in [OversamplingFactor::Off, OversamplingFactor::X2, OversamplingFactor::X4] {
            let s = clean(Settings { threshold_db: 0.0, mix: 0.5, oversampling: os, ..Settings::default() });
            let mut e = BusCompEngine::new(SR);
            e.set(s);
            let input = sine(9_000.0, 0.25, 9600);
            let (out, _) = run_mono(&mut e, &input);
            let lat = e.latency();
            for i in 2000..9600 {
                assert!((out[i] - input[i - lat]).abs() < 2e-3, "{os:?} sample {i}: {} vs {}", out[i], input[i - lat]);
            }
        }
    }

    #[test]
    fn sidechain_high_pass_ignores_deep_bass() {
        let settings = |hpf| clean(Settings { threshold_db: -20.0, sc_hpf_hz: hpf, oversampling: OversamplingFactor::Off, ..Settings::default() });
        let input = sine(40.0, 0.5, SR as usize);
        let mut off = BusCompEngine::new(SR);
        off.set(settings(20.0));
        let mut on = BusCompEngine::new(SR);
        on.set(settings(150.0));
        let gr_off = peak(&run_mono(&mut off, &input).1[24_000..]);
        let gr_on = peak(&run_mono(&mut on, &input).1[24_000..]);
        assert!(gr_off > 8.0, "40 Hz drives the comp without the filter: {gr_off}");
        assert!(gr_on < gr_off - 6.0, "filter lets 40 Hz through with much less reduction: {gr_on}");
    }

    #[test]
    fn stereo_link_keeps_the_image_steady() {
        let mut e = BusCompEngine::new(SR);
        e.set(clean(Settings { threshold_db: -20.0, oversampling: OversamplingFactor::Off, ..Settings::default() }));
        // Loud left, quiet right: both sides must be turned down by the same amount.
        let left = sine(200.0, 0.5, 24_000);
        let right = sine(200.0, 0.05, 24_000);
        let mut ratio_ok = true;
        for i in 0..24_000 {
            let mut f = [left[i], right[i]];
            e.process_frame(&mut f);
            if i > 12_000 && left[i].abs() > 0.1 {
                let gl = f[0] / left[i];
                let gr = f[1] / right[i];
                ratio_ok &= (gl - gr).abs() < 1e-3;
            }
        }
        assert!(ratio_ok);
    }

    #[test]
    fn auto_release_recovers_faster_after_a_hit_than_after_a_long_squeeze() {
        let mut e = BusCompEngine::new(SR);
        e.set(clean(Settings { threshold_db: -20.0, release: Release::Auto, oversampling: OversamplingFactor::Off, ..Settings::default() }));
        let recover = |e: &mut BusCompEngine, burst_ms: f32| -> usize {
            e.reset();
            let n = (burst_ms * 0.001 * SR) as usize;
            for x in sine(200.0, 0.5, n) {
                e.process_frame(&mut [x]);
            }
            let mut i = 0;
            while e.process_frame(&mut [0.0]) > 1.0 && i < 10 * SR as usize {
                i += 1;
            }
            i
        };
        let hit = recover(&mut e, 30.0);
        let long = recover(&mut e, 3000.0);
        assert!(hit * 4 < long, "hit {hit} samples vs long {long} samples");
    }

    #[test]
    fn colour_adds_harmonics_only_when_turned_up() {
        let harmonic_level = |colour: f32| -> f32 {
            let mut e = BusCompEngine::new(SR);
            e.set(Settings { threshold_db: 0.0, colour, ..Settings::default() });
            let (out, _) = run_mono(&mut e, &sine(1_000.0, 0.5, 24_000));
            // Measure the 2nd and 3rd harmonics with a simple correlation.
            let seg = &out[12_000..];
            let mut total = 0.0;
            for h in [2.0f32, 3.0] {
                let (mut re, mut im) = (0.0f32, 0.0f32);
                for (i, s) in seg.iter().enumerate() {
                    let ph = 2.0 * PI * 1_000.0 * h * i as f32 / SR;
                    re += s * ph.cos();
                    im += s * ph.sin();
                }
                total += (re * re + im * im).sqrt() / seg.len() as f32;
            }
            total
        };
        let clean = harmonic_level(0.0);
        let coloured = harmonic_level(0.6);
        assert!(clean < 1e-4, "clean harmonics {clean}");
        assert!(coloured > 0.005, "coloured harmonics {coloured}");
    }

    #[test]
    fn output_never_blows_up() {
        let mut e = BusCompEngine::new(SR);
        e.set(Settings { threshold_db: -40.0, ratio: 10.0, attack_ms: 0.1, makeup_db: 20.0, colour: 1.0, oversampling: OversamplingFactor::X4, ..Settings::default() });
        let mut seed = 1u32;
        for _ in 0..48_000 {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let x = (seed >> 8) as f32 / (1u32 << 24) as f32 * 2.0 - 1.0;
            let mut f = [x, -x];
            e.process_frame(&mut f);
            assert!(f[0].is_finite() && f[1].is_finite());
            assert!(f[0].abs() < 20.0);
        }
    }

    #[test]
    fn input_trim_acts_like_a_quieter_source() {
        // Turning Input down 6 dB must squeeze exactly like feeding a source
        // 6 dB quieter, so a hot bus can be brought to where the presets expect.
        let hot = sine(100.0, 0.9, 24_000);
        let quieter: Vec<f32> = hot.iter().map(|v| v * db_to_gain(-6.0)).collect();
        let base = clean(Settings { threshold_db: -18.0, ..Settings::default() });

        let mut trimmed = BusCompEngine::new(SR);
        trimmed.set(Settings { input_db: -6.0, ..base });
        let (out_a, gr_a) = run_mono(&mut trimmed, &hot);

        let mut plain = BusCompEngine::new(SR);
        plain.set(base);
        let (out_b, gr_b) = run_mono(&mut plain, &quieter);

        for i in 0..hot.len() {
            assert!((gr_a[i] - gr_b[i]).abs() < 1e-3, "reduction differs at {i}");
            assert!((out_a[i] - out_b[i]).abs() < 1e-4, "output differs at {i}");
        }
    }

    #[test]
    fn input_trim_also_moves_the_dry_signal_in_mix() {
        let input = sine(440.0, 0.5, 9_600);
        let mut e = BusCompEngine::new(SR);
        e.set(clean(Settings { input_db: -12.0, mix: 0.0, ..Settings::default() }));
        let (out, _) = run_mono(&mut e, &input);
        let lat = e.latency();
        let g = db_to_gain(-12.0);
        for i in lat..input.len() {
            assert!((out[i] - input[i - lat] * g).abs() < 1e-5);
        }
    }
}
