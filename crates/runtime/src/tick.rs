//! A fixed-timestep clock: real frame times in, a whole number of `tick` messages out.

/// Accumulates elapsed time and hands out fixed steps of `dt` seconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FixedStep {
    /// Seconds per step (1/60 for a 60 FPS game).
    pub dt: f64,
    /// At most this many steps per frame; time beyond it is dropped, so a stall does not make the
    /// game run hundreds of catch-up steps.
    pub max_steps: u32,
    acc: f64,
}

impl FixedStep {
    /// `hz` steps per second (clamped to 1..=1000), at most 5 per frame.
    pub fn new(hz: f64) -> FixedStep {
        let hz = if hz.is_finite() { hz.clamp(1.0, 1000.0) } else { 60.0 };
        FixedStep { dt: 1.0 / hz, max_steps: 5, acc: 0.0 }
    }

    /// Adds `elapsed` seconds (negative or non-finite counts as 0) and returns how many steps to
    /// run now.
    pub fn advance(&mut self, elapsed: f64) -> u32 {
        if elapsed.is_finite() && elapsed > 0.0 {
            self.acc += elapsed;
        }
        let mut steps = 0;
        while self.acc + 1e-12 >= self.dt && steps < self.max_steps {
            self.acc -= self.dt;
            steps += 1;
        }
        if steps == self.max_steps && self.acc >= self.dt {
            self.acc = 0.0;
        }
        steps
    }

    /// How far into the next step the clock is (0 to 1), for interpolated drawing.
    pub fn alpha(&self) -> f64 {
        (self.acc / self.dt).clamp(0.0, 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::FixedStep;

    #[test]
    fn steps_accumulate_and_clamp() {
        let mut c = FixedStep::new(60.0);
        assert_eq!(c.advance(1.0 / 120.0), 0);
        assert_eq!(c.advance(1.0 / 120.0), 1);
        assert_eq!(c.advance(3.0 / 60.0), 3);
        assert_eq!(c.advance(10.0), 5);
        assert_eq!(c.advance(0.0), 0);
        assert_eq!(c.advance(f64::NAN), 0);
        assert!(c.alpha() >= 0.0 && c.alpha() <= 1.0);
    }
}
