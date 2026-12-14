//! Small helpers for converting between decibels and plain gain, and for
//! turning a time in milliseconds into a smoothing coefficient.

/// The quietest level we bother to represent, in decibels. Anything below this
/// is treated as silence so we never take the logarithm of zero.
pub const SILENCE_DB: f32 = -120.0;

/// Decibels to a plain multiplier (0 dB = 1.0, -6 dB ≈ 0.5).
#[inline]
pub fn db_to_gain(db: f32) -> f32 {
    10f32.powf(db * 0.05)
}

/// A plain multiplier to decibels, with silence clamped to [`SILENCE_DB`].
#[inline]
pub fn gain_to_db(gain: f32) -> f32 {
    if gain <= 1e-6 {
        SILENCE_DB
    } else {
        (20.0 * gain.log10()).max(SILENCE_DB)
    }
}

/// Coefficient for a one-pole smoother that covers about 63% of a jump in
/// `time_ms` milliseconds at `sample_rate`. A time of zero means "no smoothing".
#[inline]
pub fn time_coeff(time_ms: f32, sample_rate: f32) -> f32 {
    if time_ms <= 0.0 || sample_rate <= 0.0 {
        0.0
    } else {
        (-1.0 / (time_ms * 0.001 * sample_rate)).exp()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn db_round_trip() {
        for db in [-60.0f32, -12.0, -6.0, 0.0, 6.0] {
            assert!((gain_to_db(db_to_gain(db)) - db).abs() < 1e-3);
        }
        assert_eq!(gain_to_db(0.0), SILENCE_DB);
    }

    #[test]
    fn time_coeff_reaches_63_percent() {
        let sr = 48_000.0;
        let a = time_coeff(10.0, sr);
        let mut y = 0.0f32;
        for _ in 0..480 {
            y = a * y + (1.0 - a) * 1.0;
        }
        assert!((y - 0.632).abs() < 0.01, "got {y}");
    }
}
