//! A fixed delay line. The untouched ("dry") signal goes through one of these
//! so it stays lined up with the processed signal when oversampling adds delay.
//! Without it, the Mix knob would blend two copies a few samples apart and
//! cause a hollow, phasey sound.

#[derive(Debug, Clone, Default)]
pub struct DelayLine {
    buffer: Vec<f32>,
    pos: usize,
    delay: usize,
}

impl DelayLine {
    /// Make room for delays up to `max_delay` samples. Call this outside the
    /// audio thread (it allocates).
    pub fn with_capacity(max_delay: usize) -> Self {
        Self { buffer: vec![0.0; max_delay + 1], pos: 0, delay: 0 }
    }

    pub fn set_delay(&mut self, delay: usize) {
        let delay = delay.min(self.buffer.len().saturating_sub(1));
        if delay != self.delay {
            self.delay = delay;
            self.reset();
        }
    }

    pub fn delay(&self) -> usize {
        self.delay
    }

    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        if self.delay == 0 {
            return x;
        }
        let len = self.buffer.len();
        self.buffer[self.pos] = x;
        let read = (self.pos + len - self.delay) % len;
        self.pos = (self.pos + 1) % len;
        self.buffer[read]
    }

    pub fn reset(&mut self) {
        self.buffer.iter_mut().for_each(|v| *v = 0.0);
        self.pos = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delays_by_exact_amount() {
        let mut d = DelayLine::with_capacity(64);
        d.set_delay(31);
        let out: Vec<f32> = (0..100).map(|i| d.process(if i == 0 { 1.0 } else { 0.0 })).collect();
        assert_eq!(out.iter().position(|&v| v == 1.0), Some(31));
    }
}
