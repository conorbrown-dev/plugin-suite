//! Oversampling: run a piece of processing at two or four times the session's
//! sample rate, then come back down.
//!
//! Why: saturation adds new high harmonics. At the normal rate, harmonics above
//! the top of the audio range "fold back" and land as harsh tones that aren't
//! musically related to the note (aliasing). Working at a higher rate gives
//! those harmonics room to exist, and the filter on the way back down removes
//! them cleanly.
//!
//! The filters here are "linear phase", meaning every frequency is delayed by
//! the same amount. That fixed delay is reported to REAPER, which shifts the
//! track to make up for it, and the plugin delays its dry signal by the same
//! amount so the Mix knob stays clean.

/// Length of the filter between the normal rate and 2x. Longer is sharper.
const STAGE1_TAPS: usize = 95;
/// Length of the filter between 2x and 4x. This one can be much shorter,
/// because at that rate there's far more room between audio and the images.
const STAGE2_TAPS: usize = 33;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OversamplingFactor {
    Off,
    X2,
    X4,
}

impl OversamplingFactor {
    /// How many internal samples run for each real one.
    pub fn multiplier(self) -> usize {
        match self {
            Self::Off => 1,
            Self::X2 => 2,
            Self::X4 => 4,
        }
    }

    /// Delay added by going up and back down, in samples at the session rate.
    pub fn latency(self) -> usize {
        let stage1 = (STAGE1_TAPS - 1) / 2;
        let stage2 = (STAGE2_TAPS - 1) / 4;
        match self {
            Self::Off => 0,
            Self::X2 => stage1,
            Self::X4 => stage1 + stage2,
        }
    }

    /// The largest delay any setting can add (for sizing buffers up front).
    pub fn max_latency() -> usize {
        Self::X4.latency()
    }
}

/// Modified Bessel function of the first kind, order zero (used to shape the
/// Kaiser window, which controls how much the filter rejects).
fn bessel_i0(x: f64) -> f64 {
    let mut sum = 1.0;
    let mut term = 1.0;
    let half = x / 2.0;
    for k in 1..50 {
        term *= (half / k as f64) * (half / k as f64);
        sum += term;
        if term < 1e-12 * sum {
            break;
        }
    }
    sum
}

/// Design a half-band low-pass filter: it keeps the lower half of the range and
/// removes the upper half, which is exactly what doubling or halving the rate needs.
fn design_halfband(taps: usize) -> Vec<f32> {
    assert!(taps % 2 == 1, "filter length must be odd");
    let beta = 8.0; // about 80 dB of rejection
    let centre = (taps - 1) as f64 / 2.0;
    let norm = bessel_i0(beta);
    let mut h: Vec<f64> = (0..taps)
        .map(|k| {
            let t = k as f64 - centre;
            let sinc = if t == 0.0 { 1.0 } else { (std::f64::consts::PI * t / 2.0).sin() / (std::f64::consts::PI * t / 2.0) };
            let w = (k as f64 - centre) / centre;
            let window = bessel_i0(beta * (1.0 - w * w).max(0.0).sqrt()) / norm;
            0.5 * sinc * window
        })
        .collect();
    let sum: f64 = h.iter().sum();
    h.iter_mut().for_each(|v| *v /= sum);
    h.into_iter().map(|v| v as f32).collect()
}

/// Doubles the rate: one sample in, two out.
#[derive(Debug, Clone)]
struct Upsampler2 {
    even: Vec<f32>,
    odd: Vec<f32>,
    history: Vec<f32>,
    pos: usize,
}

impl Upsampler2 {
    fn new(taps: usize) -> Self {
        let h = design_halfband(taps);
        // Inserting a zero between samples halves the level, so the filter gets
        // a gain of two to restore it. Splitting the filter into its even and
        // odd taps skips all the multiplications by those inserted zeros.
        let even: Vec<f32> = h.iter().step_by(2).map(|v| v * 2.0).collect();
        let odd: Vec<f32> = h.iter().skip(1).step_by(2).map(|v| v * 2.0).collect();
        let len = even.len();
        Self { even, odd, history: vec![0.0; len], pos: 0 }
    }

    #[inline]
    fn process(&mut self, x: f32) -> [f32; 2] {
        let len = self.history.len();
        self.pos = if self.pos == 0 { len - 1 } else { self.pos - 1 };
        self.history[self.pos] = x;
        let (mut a, mut b) = (0.0, 0.0);
        for j in 0..len {
            let s = self.history[(self.pos + j) % len];
            a += self.even[j] * s;
            if j < self.odd.len() {
                b += self.odd[j] * s;
            }
        }
        [a, b]
    }

    fn reset(&mut self) {
        self.history.iter_mut().for_each(|v| *v = 0.0);
    }
}

/// Halves the rate: two samples in, one out, with the upper half filtered away first.
#[derive(Debug, Clone)]
struct Downsampler2 {
    taps: Vec<f32>,
    history: Vec<f32>,
    pos: usize,
}

impl Downsampler2 {
    fn new(taps: usize) -> Self {
        let taps = design_halfband(taps);
        let len = taps.len();
        Self { taps, history: vec![0.0; len], pos: 0 }
    }

    #[inline]
    fn push(&mut self, x: f32) {
        let len = self.history.len();
        self.pos = if self.pos == 0 { len - 1 } else { self.pos - 1 };
        self.history[self.pos] = x;
    }

    #[inline]
    fn process(&mut self, pair: [f32; 2]) -> f32 {
        // Only the output that lines up with the first sample of each pair is
        // kept, so it's the only one worth computing.
        self.push(pair[0]);
        let len = self.history.len();
        let mut y = 0.0;
        for (k, h) in self.taps.iter().enumerate() {
            if *h != 0.0 {
                y += h * self.history[(self.pos + k) % len];
            }
        }
        self.push(pair[1]);
        y
    }

    fn reset(&mut self) {
        self.history.iter_mut().for_each(|v| *v = 0.0);
    }
}

/// Runs a per-sample function at 1x, 2x or 4x the session rate, for one channel.
#[derive(Debug, Clone)]
pub struct Oversampler {
    factor: OversamplingFactor,
    up1: Upsampler2,
    down1: Downsampler2,
    up2: Upsampler2,
    down2: Downsampler2,
}

impl Default for Oversampler {
    fn default() -> Self {
        Self::new()
    }
}

impl Oversampler {
    /// Allocates every buffer up front, so changing the factor later is safe on
    /// the audio thread.
    pub fn new() -> Self {
        Self {
            factor: OversamplingFactor::Off,
            up1: Upsampler2::new(STAGE1_TAPS),
            down1: Downsampler2::new(STAGE1_TAPS),
            up2: Upsampler2::new(STAGE2_TAPS),
            down2: Downsampler2::new(STAGE2_TAPS),
        }
    }

    pub fn factor(&self) -> OversamplingFactor {
        self.factor
    }

    pub fn set_factor(&mut self, factor: OversamplingFactor) {
        if factor != self.factor {
            self.factor = factor;
            self.reset();
        }
    }

    pub fn reset(&mut self) {
        self.up1.reset();
        self.down1.reset();
        self.up2.reset();
        self.down2.reset();
    }

    /// Run `f` on each internal sample and return one sample at the session rate.
    #[inline]
    pub fn process(&mut self, x: f32, mut f: impl FnMut(f32) -> f32) -> f32 {
        match self.factor {
            OversamplingFactor::Off => f(x),
            OversamplingFactor::X2 => {
                let [a, b] = self.up1.process(x);
                self.down1.process([f(a), f(b)])
            }
            OversamplingFactor::X4 => {
                let [a, b] = self.up1.process(x);
                let [a0, a1] = self.up2.process(a);
                let [b0, b1] = self.up2.process(b);
                let a_out = self.down2.process([f(a0), f(a1)]);
                let b_out = self.down2.process([f(b0), f(b1)]);
                self.down1.process([a_out, b_out])
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::PI;

    fn impulse_peak(factor: OversamplingFactor) -> usize {
        let mut os = Oversampler::new();
        os.set_factor(factor);
        let out: Vec<f32> = (0..200).map(|i| os.process(if i == 0 { 1.0 } else { 0.0 }, |s| s)).collect();
        out.iter()
            .enumerate()
            .max_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))
            .map(|(i, _)| i)
            .unwrap()
    }

    #[test]
    fn reported_latency_matches_real_delay() {
        for f in [OversamplingFactor::Off, OversamplingFactor::X2, OversamplingFactor::X4] {
            assert_eq!(impulse_peak(f), f.latency(), "{f:?}");
        }
    }

    /// Level change of a sine passing straight through, in dB.
    fn passthrough_db(factor: OversamplingFactor, freq: f32, sr: f32) -> f32 {
        let mut os = Oversampler::new();
        os.set_factor(factor);
        let n = 8192;
        let mut peak = 0.0f32;
        for i in 0..n {
            let x = (2.0 * PI * freq * i as f32 / sr).sin();
            let y = os.process(x, |s| s);
            if i > 1000 {
                peak = peak.max(y.abs());
            }
        }
        20.0 * peak.log10()
    }

    #[test]
    fn audio_band_passes_unchanged() {
        for f in [OversamplingFactor::X2, OversamplingFactor::X4] {
            for (freq, sr, tol) in [(100.0, 48_000.0, 0.01), (10_000.0, 48_000.0, 0.01), (18_000.0, 48_000.0, 0.05), (18_000.0, 44_100.0, 0.2)] {
                let db = passthrough_db(f, freq, sr);
                assert!(db.abs() < tol, "{f:?} {freq} Hz @ {sr}: {db} dB");
            }
        }
    }

    /// Energy that lands away from the harmonics of the test tone (that's
    /// aliasing), relative to the whole output, after hard clipping.
    fn alias_ratio(factor: OversamplingFactor) -> f32 {
        let sr = 48_000.0;
        let freq = 4_987.0; // harmonics above 24 kHz fold back to unrelated places
        let mut os = Oversampler::new();
        os.set_factor(factor);
        let n = 16_384;
        let out: Vec<f32> = (0..n)
            .map(|i| os.process(0.9 * (2.0 * PI * freq * i as f32 / sr).sin(), |s| (s * 4.0).tanh()))
            .collect();
        // Remove the tone and its in-band harmonics with a sliding comparison:
        // measure the spectrum with a simple DFT at many bins and count the
        // bins that aren't near a harmonic.
        let segment = &out[4096..];
        let len = segment.len();
        let window: Vec<f32> = (0..len).map(|i| 0.5 - 0.5 * (2.0 * PI * i as f32 / len as f32).cos()).collect();
        let mut alias = 0.0f64;
        let mut total = 0.0f64;
        let bins = 600;
        for b in 1..bins {
            let f = b as f32 * (sr / 2.0) / bins as f32;
            let (mut re, mut im) = (0.0f64, 0.0f64);
            for (i, s) in segment.iter().enumerate() {
                let ph = 2.0 * PI * f * i as f32 / sr;
                re += (s * window[i] * ph.cos()) as f64;
                im += (s * window[i] * ph.sin()) as f64;
            }
            let p = re * re + im * im;
            total += p;
            let harmonic = (f / freq).round();
            if (f - harmonic * freq).abs() > 150.0 {
                alias += p;
            }
        }
        (alias / total) as f32
    }

    #[test]
    fn oversampling_reduces_aliasing() {
        let off = alias_ratio(OversamplingFactor::Off);
        let x2 = alias_ratio(OversamplingFactor::X2);
        let x4 = alias_ratio(OversamplingFactor::X4);
        assert!(x2 < off * 0.5, "2x {x2} vs off {off}");
        assert!(x4 < x2, "4x {x4} vs 2x {x2}");
    }
}
