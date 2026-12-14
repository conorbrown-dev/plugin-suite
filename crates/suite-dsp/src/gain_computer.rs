//! The "decision" part of a compressor: given how loud the signal is right now,
//! how many decibels should it be turned down?

/// Works out the gain reduction for a given level, using a threshold, a ratio
/// and a soft knee. All values are in decibels.
#[derive(Debug, Clone, Copy)]
pub struct GainComputer {
    pub threshold_db: f32,
    pub ratio: f32,
    /// Width of the soft knee. Zero is a hard knee.
    pub knee_db: f32,
}

impl GainComputer {
    pub fn new(threshold_db: f32, ratio: f32, knee_db: f32) -> Self {
        Self { threshold_db, ratio, knee_db }
    }

    /// How many decibels to turn down (always zero or positive) for a signal at
    /// `level_db`.
    ///
    /// In words: below the knee nothing happens. Above the knee, every decibel
    /// over the threshold comes out as only (1 / ratio) of a decibel, so the
    /// rest is the reduction. Inside the knee the ratio fades in gradually.
    #[inline]
    pub fn reduction_db(&self, level_db: f32) -> f32 {
        let ratio = self.ratio.max(1.0);
        let slope = 1.0 - 1.0 / ratio;
        let over = level_db - self.threshold_db;
        let half_knee = self.knee_db * 0.5;

        if self.knee_db > 0.0 && over.abs() <= half_knee {
            let into_knee = over + half_knee;
            slope * into_knee * into_knee / (2.0 * self.knee_db)
        } else if over > 0.0 {
            slope * over
        } else {
            0.0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn below_threshold_does_nothing() {
        let gc = GainComputer::new(-20.0, 4.0, 0.0);
        assert_eq!(gc.reduction_db(-30.0), 0.0);
        assert_eq!(gc.reduction_db(-20.0), 0.0);
    }

    #[test]
    fn ratio_above_threshold() {
        // 12 dB over at 4:1 comes out 3 dB over, so 9 dB of reduction.
        let gc = GainComputer::new(-20.0, 4.0, 0.0);
        assert!((gc.reduction_db(-8.0) - 9.0).abs() < 1e-4);
        // 10:1 with 10 dB over gives 9 dB of reduction.
        let gc = GainComputer::new(-20.0, 10.0, 0.0);
        assert!((gc.reduction_db(-10.0) - 9.0).abs() < 1e-4);
    }

    #[test]
    fn soft_knee_is_continuous_and_gentle() {
        let gc = GainComputer::new(-20.0, 4.0, 6.0);
        // Joins the hard curve at both edges of the knee.
        assert!(gc.reduction_db(-23.0).abs() < 1e-5);
        assert!((gc.reduction_db(-17.0) - 0.75 * 3.0).abs() < 1e-4);
        // At the threshold itself a soft knee is already compressing a little.
        let mid = gc.reduction_db(-20.0);
        assert!(mid > 0.0 && mid < 1.0);
        // Never decreases as the level rises.
        let mut last = 0.0;
        for i in 0..400 {
            let r = gc.reduction_db(-40.0 + i as f32 * 0.1);
            assert!(r >= last - 1e-6);
            last = r;
        }
    }
}
