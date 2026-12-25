//! How late sound is: the latency an audio driver reports for a stream,
//! and the delay measured through a loopback cable.
//!
//! [`ReportedLatency`] is fed from a stream's callback with the driver's
//! own figure (how long after an output callback its first frame is
//! heard, or how long before an input callback its first frame was
//! captured). Some drivers report unevenly: Windows' shared mode times
//! each input callback when it is read, so reports jump between a full
//! period, a small remainder and, after a late wake, two periods. So two
//! figures are kept: the last report as it came, and a steady one, the
//! usual full-period report of the last few dozen callbacks.
//!
//! [`sweep`] and [`lag`] measure the real delay: play the sweep out,
//! record it back, and find how far the recording lies behind.

use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering::Relaxed};
use std::time::Duration;

/// Reports kept for the steady figure.
const KEPT: usize = 64;
/// A report longer than this is a mismatched clock, not a latency.
const PLAUSIBLE: Duration = Duration::from_secs(1);
/// No report yet.
const NONE: u32 = u32::MAX;

/// One stream's reported latency: a new one for each stream opened, since
/// reports from a stream that stopped stay. Writing is wait-free, for the
/// audio callback; reading allocates nothing. Some drivers report a
/// stand-in (PipeWire one quantum when it has no figure), which reads as
/// a real one here.
pub struct ReportedLatency {
    /// In microseconds, [`NONE`] where nothing was reported yet.
    reports: [AtomicU32; KEPT],
    next: AtomicUsize,
    last: AtomicU32,
}

impl Default for ReportedLatency {
    fn default() -> Self {
        Self {
            reports: [const { AtomicU32::new(NONE) }; KEPT],
            next: AtomicUsize::new(0),
            last: AtomicU32::new(NONE),
        }
    }
}

impl ReportedLatency {
    /// The driver's figure for this callback. An implausible one is
    /// dropped. Real-time safe.
    pub fn report(&self, latency: Duration) {
        if latency > PLAUSIBLE {
            return;
        }
        let micros = latency.as_micros() as u32;
        self.last.store(micros, Relaxed);
        let slot = self.next.fetch_add(1, Relaxed) % KEPT;
        self.reports[slot].store(micros, Relaxed);
    }

    /// The last report, as it came.
    pub fn last(&self) -> Option<Duration> {
        micros(self.last.load(Relaxed))
    }

    /// The usual full-period report: the median of the recent reports
    /// that are at least half the largest of them, so small remainders
    /// between full periods don't count, and a lone long report after a
    /// late wake doesn't either.
    pub fn steady(&self) -> Option<Duration> {
        // On the stack: callable from an audio thread too.
        let mut all = [NONE; KEPT];
        let mut n = 0;
        for r in &self.reports {
            let r = r.load(Relaxed);
            if r != NONE {
                all[n] = r;
                n += 1;
            }
        }
        if n == 0 {
            return None;
        }
        let all = &mut all[..n];
        all.sort_unstable();
        // The largest that isn't a lone outlier: the 90th percentile.
        let high = all[(n * 9 / 10).min(n - 1)];
        // Sorted, so the full-period reports are one run.
        let from = all.partition_point(|&r| r < high / 2);
        let to = all.partition_point(|&r| r <= high);
        micros(all[from + (to - from) / 2])
    }

    /// [`ReportedLatency::steady`] in frames at `rate`.
    pub fn steady_frames(&self, rate: f64) -> Option<usize> {
        self.steady()
            .map(|d| (d.as_secs_f64() * rate).round() as usize)
    }
}

fn micros(value: u32) -> Option<Duration> {
    (value != NONE).then(|| Duration::from_micros(value as u64))
}

/// A rising sine sweep (200 Hz to 6 kHz) with faded ends, `frames` long
/// at `rate`, at -12 dBFS: sharp in time once correlated, and kind to
/// speakers if the cable isn't in.
pub fn sweep(frames: usize, rate: f64) -> Vec<f32> {
    let (from, to) = (200.0f64, 6_000.0f64);
    let seconds = frames as f64 / rate;
    let fade = (frames / 20).max(1);
    (0..frames)
        .map(|i| {
            let t = i as f64 / rate;
            // The phase of a linear sweep.
            let phase = std::f64::consts::TAU * (from * t + (to - from) * t * t / (2.0 * seconds));
            let edge = (i.min(frames - 1 - i) as f64 / fade as f64).min(1.0);
            (phase.sin() * edge * 0.25) as f32
        })
        .collect()
}

/// How many frames `recorded` lies behind `played`, looking up to
/// `furthest` frames back, and how alike the two are there (0 to 1).
/// None when the recording holds nothing like what was played (no cable,
/// or the input is off). Takes seconds for a second of `furthest`: not
/// for a UI or audio thread.
pub fn lag(played: &[f32], recorded: &[f32], furthest: usize) -> Option<(usize, f32)> {
    let n = played.len();
    let energy: f64 = played.iter().map(|&s| s as f64 * s as f64).sum();
    if energy <= 0.0 || recorded.len() < n {
        return None;
    }
    // A steady offset on the input would count as sound.
    let mean = recorded.iter().map(|&s| s as f64).sum::<f64>() / recorded.len() as f64;
    let recorded: Vec<f32> = recorded.iter().map(|&s| (s as f64 - mean) as f32).collect();
    let furthest = furthest.min(recorded.len() - n);
    // The window's energy, kept as it slides.
    let mut got_energy: f64 = recorded[..n].iter().map(|&s| s as f64 * s as f64).sum();
    let mut best = (0usize, 0.0f32);
    for lag in 0..=furthest {
        let got = &recorded[lag..lag + n];
        let dot: f32 = played.iter().zip(got).map(|(a, b)| a * b).sum();
        let alike = (dot.abs() as f64 / (energy * got_energy).sqrt().max(1e-12)) as f32;
        if alike > best.1 {
            best = (lag, alike);
        }
        if lag < furthest {
            let (gone, new) = (recorded[lag] as f64, recorded[lag + n] as f64);
            got_energy = (got_energy - gone * gone + new * new).max(0.0);
        }
    }
    (best.1 >= 0.5).then_some(best)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(v: f64) -> Duration {
        Duration::from_secs_f64(v / 1000.0)
    }

    #[test]
    fn a_steady_driver_reads_as_it_reports() {
        let l = ReportedLatency::default();
        assert_eq!(l.steady(), None);
        assert_eq!(l.last(), None);
        for _ in 0..100 {
            l.report(ms(5.3));
        }
        assert_eq!(l.steady(), Some(ms(5.3)));
        assert_eq!(l.last(), Some(ms(5.3)));
        assert_eq!(l.steady_frames(48_000.0), Some(254));
    }

    /// Windows' shared mode at 48 kHz with 480-frame periods: runs of the
    /// full period (about 10.1 ms), runs of a small remainder between
    /// them, now and then a little more, and two periods after a late
    /// wake.
    #[test]
    fn uneven_reports_settle_on_the_full_period() {
        let l = ReportedLatency::default();
        let pattern = [
            10.1, 10.2, 10.3, 0.4, 1.9, 2.4, 10.1, 10.2, 11.1, 10.3, 0.0, 1.2, 10.2, 20.6, 10.1,
            10.3, 12.2, 0.9, 10.2, 10.1,
        ];
        for _ in 0..5 {
            for v in pattern {
                l.report(ms(v));
            }
        }
        let steady = l.steady().unwrap().as_secs_f64() * 1000.0;
        assert!((10.0..=10.4).contains(&steady), "{steady}");
        // The last report is whatever came last.
        assert_eq!(l.last(), Some(ms(10.1)));
    }

    #[test]
    fn a_new_buffer_size_shows_within_the_kept_reports() {
        let l = ReportedLatency::default();
        for _ in 0..KEPT {
            l.report(ms(10.0));
        }
        for _ in 0..KEPT {
            l.report(ms(2.7));
        }
        assert_eq!(l.steady(), Some(ms(2.7)));
    }

    #[test]
    fn a_mismatched_clock_is_dropped() {
        let l = ReportedLatency::default();
        l.report(Duration::from_secs(40));
        assert_eq!(l.last(), None);
    }

    #[test]
    fn the_sweep_is_found_where_it_was_delayed() {
        let rate = 48_000.0;
        let played = sweep(12_000, rate);
        assert!(played.iter().all(|s| s.abs() <= 0.25));
        for delay in [0usize, 1, 313, 4_000] {
            // Quieter, inverted and with some hum, as a real return is.
            let mut recorded = vec![0.0f32; 24_000];
            for (i, s) in played.iter().enumerate() {
                recorded[delay + i] = -0.3 * s;
            }
            for (i, r) in recorded.iter_mut().enumerate() {
                *r += 0.002 * (i as f32 * 0.0065).sin() + 0.05;
            }
            let (found, alike) = lag(&played, &recorded, 8_000).unwrap();
            assert_eq!(found, delay);
            assert!(alike > 0.9);
        }
        // Nothing came back.
        assert_eq!(lag(&played, &vec![0.0; 24_000], 8_000), None);
        let hum: Vec<f32> = (0..24_000)
            .map(|i| 0.01 * (i as f32 * 0.0065).sin())
            .collect();
        assert_eq!(lag(&played, &hum, 8_000), None);
    }
}
