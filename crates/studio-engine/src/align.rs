//! A track's alignment delay, for delay compensation: every track is
//! heard as late as the track with the most latency, so each one waits
//! here for the difference.
//!
//! The line is made off the audio thread and never grows. A new delay
//! fades in over ten milliseconds while the old one fades out, so a
//! latency change doesn't click; the delay a set starts with is there
//! from its first frame.

/// The longest a track waits, in frames (341 ms at 48 kHz). A track whose
/// own chain reports more than this is left uncompensated.
pub const LIMIT: usize = (1 << 14) - 1;

pub struct Align {
    /// A power of two long.
    line: Vec<[f32; 2]>,
    at: usize,
    delay: usize,
    /// The delay being faded away from, and the frames left of the fade.
    from: usize,
    fading: usize,
    fade: usize,
    /// Nothing has passed yet: the first delay is taken up at once.
    fresh: bool,
}

impl Align {
    pub fn new(rate: f64) -> Align {
        Align {
            line: vec![[0.0; 2]; LIMIT + 1],
            at: 0,
            delay: 0,
            from: 0,
            fading: 0,
            fade: ((rate * 0.010) as usize).max(1),
            fresh: true,
        }
    }

    /// The delay it is at, or on its way to.
    pub fn delay(&self) -> usize {
        self.delay
    }

    /// Delays `buf` in place by `delay` frames (at most [`LIMIT`]). A new
    /// delay is taken up once the last change has faded in.
    pub fn process(&mut self, buf: &mut [[f32; 2]], delay: usize) {
        let mask = self.line.len() - 1;
        let delay = delay.min(LIMIT);
        if self.fresh {
            self.fresh = false;
            self.delay = delay;
        } else if delay != self.delay && self.fading == 0 {
            self.from = self.delay;
            self.delay = delay;
            self.fading = self.fade;
        }
        if self.delay == 0 && self.fading == 0 {
            // Kept all the same, for the moment a delay starts.
            for f in buf.iter() {
                self.line[self.at & mask] = *f;
                self.at = self.at.wrapping_add(1);
            }
            return;
        }
        for f in buf.iter_mut() {
            self.line[self.at & mask] = *f;
            let new = self.line[self.at.wrapping_sub(self.delay) & mask];
            *f = if self.fading > 0 {
                let old = self.line[self.at.wrapping_sub(self.from) & mask];
                let k = self.fading as f32 / self.fade as f32;
                self.fading -= 1;
                [
                    old[0] * k + new[0] * (1.0 - k),
                    old[1] * k + new[1] * (1.0 - k),
                ]
            } else {
                new
            };
            self.at = self.at.wrapping_add(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ramp(n: usize) -> Vec<[f32; 2]> {
        (0..n).map(|i| [i as f32, -(i as f32)]).collect()
    }

    #[test]
    fn no_delay_changes_nothing() {
        let mut a = Align::new(48_000.0);
        let mut buf = ramp(1000);
        a.process(&mut buf, 0);
        assert_eq!(buf, ramp(1000));
    }

    #[test]
    fn a_delay_is_exact_once_faded_in_across_blocks() {
        let mut a = Align::new(48_000.0);
        let all = ramp(4000);
        let mut out = Vec::new();
        for block in all.chunks(256) {
            let mut b = block.to_vec();
            a.process(&mut b, 100);
            out.extend(b);
        }
        // A set's first delay doesn't fade in.
        assert_eq!(out[..100], vec![[0.0; 2]; 100]);
        for i in 100..4000 {
            assert_eq!(out[i], all[i - 100], "frame {i}");
        }
    }

    #[test]
    fn a_change_fades_without_a_jump() {
        let mut a = Align::new(48_000.0);
        // A slow sine: any jump shows as a step far over its slope.
        let sine: Vec<[f32; 2]> = (0..20_000).map(|i| [(i as f32 * 0.01).sin(); 2]).collect();
        let mut out = Vec::new();
        for (n, block) in sine.chunks(256).enumerate() {
            let mut b = block.to_vec();
            a.process(&mut b, [0, 700, 64, 5000][(n / 16) % 4]);
            out.extend(b);
        }
        for w in out.windows(2) {
            assert!((w[1][0] - w[0][0]).abs() < 0.05, "{w:?}");
        }
    }

    #[test]
    fn more_than_the_limit_waits_the_limit() {
        let mut a = Align::new(48_000.0);
        let mut b = vec![[0.0; 2]; 64];
        a.process(&mut b, usize::MAX);
        assert_eq!(a.delay(), LIMIT);
    }
}
