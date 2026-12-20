//! The `Serato BeatGrid` tag: version `01 00`, a big-endian u32 count of
//! markers, then the markers, 8 bytes each, and one byte Serato changes at
//! random. Every marker but the last is a position (seconds, f32) and the
//! beats (u32) to the next marker; the last is a position and the tempo
//! (f32) from there on. A grid with tempo changes is one marker per change.

use opendj_engine::beats::GridMarker;

/// The grid's markers, each with its tempo. None when the tag isn't one
/// or its markers don't run forward with a tempo.
pub fn parse(payload: &[u8]) -> Option<Vec<GridMarker>> {
    let rest = payload.strip_prefix(&[1, 0])?;
    let count = u32::from_be_bytes(rest.get(..4)?.try_into().ok()?) as usize;
    if count == 0 || count > 100_000 {
        return None;
    }
    let body = rest.get(4..4 + 8 * count)?;
    let f32_at = |at: usize| f32::from_be_bytes(body[at..at + 4].try_into().unwrap());
    let u32_at = |at: usize| u32::from_be_bytes(body[at..at + 4].try_into().unwrap());
    let seconds: Vec<f64> = (0..count).map(|i| f64::from(f32_at(8 * i))).collect();
    if seconds[0] < 0.0 || seconds.windows(2).any(|w| w[1] <= w[0]) {
        return None;
    }
    let mut markers = Vec::with_capacity(count);
    for i in 0..count - 1 {
        let beats = u32_at(8 * i + 4);
        if beats == 0 {
            return None;
        }
        let bpm = 60.0 * f64::from(beats) / (seconds[i + 1] - seconds[i]);
        markers.push(GridMarker {
            seconds: seconds[i],
            bpm,
        });
    }
    let bpm = f64::from(f32_at(8 * (count - 1) + 4));
    if !(bpm.is_finite() && bpm > 0.0) {
        return None;
    }
    markers.push(GridMarker {
        seconds: seconds[count - 1],
        bpm,
    });
    Some(markers)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A `Serato BeatGrid` payload: `steps` are each marker's position
    /// and beats to the next, then the last marker's position and tempo.
    pub fn tag(steps: &[(f32, u32)], last: (f32, f32)) -> Vec<u8> {
        let mut b = vec![1, 0];
        b.extend_from_slice(&(steps.len() as u32 + 1).to_be_bytes());
        for &(s, beats) in steps {
            b.extend_from_slice(&s.to_be_bytes());
            b.extend_from_slice(&beats.to_be_bytes());
        }
        b.extend_from_slice(&last.0.to_be_bytes());
        b.extend_from_slice(&last.1.to_be_bytes());
        b.push(0x2a);
        b
    }

    #[test]
    fn steady_grid() {
        let m = parse(&tag(&[], (0.125, 124.0))).unwrap();
        assert_eq!(
            m,
            [GridMarker {
                seconds: 0.125,
                bpm: 124.0
            }]
        );
    }

    #[test]
    fn tempo_changes_keep_a_marker_each() {
        // 64 beats at 120 from 0.5 s, then 125 from 32.5 s.
        let m = parse(&tag(&[(0.5, 64)], (32.5, 125.0))).unwrap();
        assert_eq!(m.len(), 2);
        assert!((m[0].bpm - 120.0).abs() < 1e-6);
        assert_eq!(m[1].seconds, 32.5);
        assert_eq!(m[1].bpm, 125.0);
    }

    #[test]
    fn rejects_broken_grids() {
        assert_eq!(parse(&[]), None);
        assert_eq!(parse(&[2, 0, 0, 0, 0, 1]), None);
        assert_eq!(parse(&tag(&[], (0.0, 0.0))), None);
        assert_eq!(parse(&tag(&[(5.0, 4)], (1.0, 120.0))), None);
        assert_eq!(parse(&tag(&[(0.0, 0)], (1.0, 120.0))), None);
        let mut short = tag(&[], (0.0, 120.0));
        short.truncate(8);
        assert_eq!(parse(&short), None);
    }
}
