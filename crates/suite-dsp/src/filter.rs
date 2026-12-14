//! Filters: a general two-pole filter (used as the sidechain high-pass) and a
//! very gentle DC blocker.

use std::f32::consts::PI;

/// A standard two-pole ("biquad") filter. We only need the high-pass shape for
/// now, but later plugins (tape head bump, tone controls) will add more shapes.
#[derive(Debug, Clone, Copy, Default)]
pub struct Biquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1: f32,
    z2: f32,
}

impl Biquad {
    /// A pass-through filter that changes nothing.
    pub fn identity() -> Self {
        Self { b0: 1.0, ..Default::default() }
    }

    /// Set this filter to a 12 dB-per-octave high-pass at `freq_hz`.
    /// `q` of 0.707 gives the smooth, no-bump Butterworth shape.
    pub fn set_highpass(&mut self, freq_hz: f32, q: f32, sample_rate: f32) {
        let freq = freq_hz.clamp(1.0, sample_rate * 0.45);
        let w0 = 2.0 * PI * freq / sample_rate;
        let (sin_w0, cos_w0) = w0.sin_cos();
        let alpha = sin_w0 / (2.0 * q);
        let a0 = 1.0 + alpha;
        self.b0 = (1.0 + cos_w0) / 2.0 / a0;
        self.b1 = -(1.0 + cos_w0) / a0;
        self.b2 = (1.0 + cos_w0) / 2.0 / a0;
        self.a1 = -2.0 * cos_w0 / a0;
        self.a2 = (1.0 - alpha) / a0;
    }

    /// Set this filter to a 12 dB-per-octave low-pass at `freq_hz`.
    pub fn set_lowpass(&mut self, freq_hz: f32, q: f32, sample_rate: f32) {
        let freq = freq_hz.clamp(1.0, sample_rate * 0.45);
        let w0 = 2.0 * PI * freq / sample_rate;
        let (sin_w0, cos_w0) = w0.sin_cos();
        let alpha = sin_w0 / (2.0 * q);
        let a0 = 1.0 + alpha;
        self.b0 = (1.0 - cos_w0) / 2.0 / a0;
        self.b1 = (1.0 - cos_w0) / a0;
        self.b2 = (1.0 - cos_w0) / 2.0 / a0;
        self.a1 = -2.0 * cos_w0 / a0;
        self.a2 = (1.0 - alpha) / a0;
    }

    /// Run one sample through the filter.
    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * y + self.z2;
        self.z2 = self.b2 * x - self.a2 * y;
        y
    }

    /// Forget any sound held inside the filter.
    pub fn reset(&mut self) {
        self.z1 = 0.0;
        self.z2 = 0.0;
    }
}

/// Removes any steady offset (DC) from a signal while leaving everything you
/// can hear untouched. Uneven saturation creates such an offset, so the colour
/// stage runs its added harmonics through one of these.
#[derive(Debug, Clone, Copy)]
pub struct DcBlocker {
    r: f32,
    x1: f32,
    y1: f32,
}

impl DcBlocker {
    /// `cutoff_hz` around 5 Hz is well below anything audible.
    pub fn new(cutoff_hz: f32, sample_rate: f32) -> Self {
        let r = (-2.0 * PI * cutoff_hz / sample_rate).exp();
        Self { r, x1: 0.0, y1: 0.0 }
    }

    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        let y = x - self.x1 + self.r * self.y1;
        self.x1 = x;
        self.y1 = y;
        y
    }

    pub fn reset(&mut self) {
        self.x1 = 0.0;
        self.y1 = 0.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Level of a sine at `freq` after the filter settles, in decibels.
    fn response_db(filter: &mut Biquad, freq: f32, sr: f32) -> f32 {
        filter.reset();
        let n = (sr as usize) / 2;
        let mut peak = 0.0f32;
        for i in 0..n {
            let x = (2.0 * PI * freq * i as f32 / sr).sin();
            let y = filter.process(x);
            if i > n / 2 {
                peak = peak.max(y.abs());
            }
        }
        crate::util::gain_to_db(peak)
    }

    #[test]
    fn highpass_shape() {
        let sr = 48_000.0;
        let mut hp = Biquad::identity();
        hp.set_highpass(100.0, std::f32::consts::FRAC_1_SQRT_2, sr);
        assert!((response_db(&mut hp, 100.0, sr) + 3.0).abs() < 0.3, "-3 dB at cutoff");
        assert!(response_db(&mut hp, 1_000.0, sr).abs() < 0.1, "flat well above");
        assert!(response_db(&mut hp, 25.0, sr) < -22.0, "12 dB/oct below");
    }

    #[test]
    fn dc_blocker_removes_offset() {
        let sr = 48_000.0;
        let mut dc = DcBlocker::new(5.0, sr);
        let mut y = 0.0;
        for _ in 0..(sr as usize) {
            y = dc.process(0.5);
        }
        assert!(y.abs() < 1e-3);
    }
}
