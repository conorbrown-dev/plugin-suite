//! Ballistics: how quickly a compressor starts turning down (attack) and lets go
//! (release). These work on the gain reduction in decibels, which is what makes
//! release sound even whether the compressor was pushing 1 dB or 10 dB.

use crate::util::time_coeff;

/// A plain attack/release smoother with fixed times.
#[derive(Debug, Clone, Copy, Default)]
pub struct GainSmoother {
    attack: f32,
    release: f32,
    state: f32,
}

impl GainSmoother {
    pub fn set_times(&mut self, attack_ms: f32, release_ms: f32, sample_rate: f32) {
        self.attack = time_coeff(attack_ms, sample_rate);
        self.release = time_coeff(release_ms, sample_rate);
    }

    /// Move one sample toward `target_db` (a reduction, zero or positive) and
    /// return the smoothed reduction.
    #[inline]
    pub fn process(&mut self, target_db: f32) -> f32 {
        let coeff = if target_db > self.state { self.attack } else { self.release };
        self.state = coeff * self.state + (1.0 - coeff) * target_db;
        self.state
    }

    pub fn value(&self) -> f32 {
        self.state
    }

    pub fn reset(&mut self) {
        self.state = 0.0;
    }
}

/// Program-dependent release, the "Auto" setting on classic bus compressors.
///
/// It runs two smoothers at once. The fast one lets go quickly, so a single
/// drum hit recovers fast and doesn't make the bus pump. The slow one only
/// builds up when the compressor has been working for a while, and it lets go
/// slowly. The output follows whichever is pushing harder. So short peaks
/// release fast and long, dense passages release slowly and smoothly.
#[derive(Debug, Clone, Copy, Default)]
pub struct AutoReleaseSmoother {
    fast: GainSmoother,
    slow_charge: f32,
    slow_release: f32,
    slow_state: f32,
}

impl AutoReleaseSmoother {
    /// Fast release used for short peaks.
    pub const FAST_RELEASE_MS: f32 = 100.0;
    /// How long the compressor has to keep working before the slow part takes over.
    pub const SLOW_CHARGE_MS: f32 = 450.0;
    /// Slow release used after long stretches of compression.
    pub const SLOW_RELEASE_MS: f32 = 1_600.0;

    pub fn set_attack(&mut self, attack_ms: f32, sample_rate: f32) {
        self.fast.set_times(attack_ms, Self::FAST_RELEASE_MS, sample_rate);
        self.slow_charge = time_coeff(Self::SLOW_CHARGE_MS, sample_rate);
        self.slow_release = time_coeff(Self::SLOW_RELEASE_MS, sample_rate);
    }

    #[inline]
    pub fn process(&mut self, target_db: f32) -> f32 {
        let fast = self.fast.process(target_db);
        let coeff = if fast > self.slow_state { self.slow_charge } else { self.slow_release };
        self.slow_state = coeff * self.slow_state + (1.0 - coeff) * fast;
        fast.max(self.slow_state)
    }

    pub fn reset(&mut self) {
        self.fast.reset();
        self.slow_state = 0.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48_000.0;

    fn ms(n: f32) -> usize {
        (n * 0.001 * SR) as usize
    }

    #[test]
    fn attack_and_release_times() {
        let mut s = GainSmoother::default();
        s.set_times(10.0, 300.0, SR);
        for _ in 0..ms(10.0) {
            s.process(10.0);
        }
        assert!((s.value() - 6.32).abs() < 0.1, "attack 63% in 10 ms, got {}", s.value());
        for _ in 0..ms(200.0) {
            s.process(10.0);
        }
        let start = s.value();
        for _ in 0..ms(300.0) {
            s.process(0.0);
        }
        assert!((s.value() - start * 0.368).abs() < 0.1, "release 63% in 300 ms");
    }

    /// Time for the reduction to fall from its peak to 1 dB after the signal stops.
    fn recovery_ms(squeeze_ms: f32) -> f32 {
        let mut s = AutoReleaseSmoother::default();
        s.set_attack(1.0, SR);
        for _ in 0..ms(squeeze_ms) {
            s.process(6.0);
        }
        let mut n = 0;
        while s.process(0.0) > 1.0 && n < ms(10_000.0) {
            n += 1;
        }
        n as f32 * 1000.0 / SR
    }

    #[test]
    fn auto_release_depends_on_how_long_it_squeezed() {
        let short = recovery_ms(20.0);
        let long = recovery_ms(3_000.0);
        assert!(short < 300.0, "short peak recovers fast: {short} ms");
        assert!(long > 1_500.0, "long squeeze recovers slowly: {long} ms");
    }
}
