//! The "colour" stage: the small, level-dependent distortion that analog
//! compressors add from their circuits.
//!
//! How it behaves, in words: quiet signals pass through almost exactly as they
//! were. As the level rises, peaks get rounded off a little, and a slight
//! lopsidedness in the curve adds even harmonics, which sound warm rather than
//! harsh. The Colour knob blends in only the difference this curve makes, so at
//! zero the signal is untouched, not just "nearly clean".

use crate::filter::DcBlocker;

#[derive(Debug, Clone, Copy)]
pub struct Colour {
    amount: f32,
    drive: f32,
    bias: f32,
    bias_tanh: f32,
    slope_norm: f32,
    dc: DcBlocker,
}

impl Colour {
    /// `sample_rate` is the rate this stage runs at, including oversampling.
    pub fn new(sample_rate: f32) -> Self {
        let mut c = Self {
            amount: 0.0,
            drive: 1.0,
            bias: 0.0,
            bias_tanh: 0.0,
            slope_norm: 1.0,
            dc: DcBlocker::new(5.0, sample_rate),
        };
        c.set_amount(0.0);
        c
    }

    pub fn set_sample_rate(&mut self, sample_rate: f32) {
        self.dc = DcBlocker::new(5.0, sample_rate);
    }

    /// `amount` from 0 (clean) to 1 (heavy).
    pub fn set_amount(&mut self, amount: f32) {
        let amount = amount.clamp(0.0, 1.0);
        if amount == self.amount {
            return;
        }
        self.amount = amount;
        // More colour pushes harder into the curve and makes it a little more lopsided.
        self.drive = 1.0 + 3.0 * amount;
        self.bias = 0.15 * amount;
        self.bias_tanh = self.bias.tanh();
        // Keep quiet signals at the same level whatever the drive.
        self.slope_norm = 1.0 / (self.drive * (1.0 - self.bias_tanh * self.bias_tanh));
    }

    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        if self.amount <= 0.0 {
            return x;
        }
        let shaped = ((self.drive * x + self.bias).tanh() - self.bias_tanh) * self.slope_norm;
        x + self.amount * self.dc.process(shaped - x)
    }

    pub fn reset(&mut self) {
        self.dc.reset();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_amount_is_bit_exact() {
        let mut c = Colour::new(48_000.0);
        c.set_amount(0.0);
        for x in [-0.9f32, -0.1, 0.0, 0.3, 1.2] {
            assert_eq!(c.process(x), x);
        }
    }

    #[test]
    fn quiet_signals_stay_clean_loud_ones_get_rounded() {
        let sr = 48_000.0;
        let mut c = Colour::new(sr);
        c.set_amount(1.0);
        let run = |c: &mut Colour, amp: f32| -> f32 {
            c.reset();
            let mut err = 0.0f32;
            for i in 0..4800 {
                let x = amp * (2.0 * std::f32::consts::PI * 100.0 * i as f32 / sr).sin();
                let y = c.process(x);
                if i > 2400 {
                    err = err.max((y - x).abs() / amp);
                }
            }
            err
        };
        let quiet = run(&mut c, 0.01);
        let loud = run(&mut c, 0.5);
        assert!(quiet < 0.01, "quiet change {quiet}");
        assert!(loud > 0.1, "loud change {loud}");
    }
}
