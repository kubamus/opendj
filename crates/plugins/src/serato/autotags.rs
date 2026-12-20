//! The `Serato Autotags` tag: version `01 01`, then three zero-terminated
//! ASCII numbers: the BPM Serato's analysis found, its auto gain and the
//! track gain the DJ set, both in dB.

/// What a `Serato Autotags` tag holds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Autotags {
    pub bpm: f32,
    pub auto_gain: f32,
    pub gain_db: f32,
}

pub fn parse(payload: &[u8]) -> Option<Autotags> {
    let rest = payload.strip_prefix(&[1, 1])?;
    let mut values = rest
        .split(|&b| b == 0)
        .map(|s| std::str::from_utf8(s).ok()?.trim().parse::<f32>().ok());
    Some(Autotags {
        bpm: values.next()??,
        auto_gain: values.next()??,
        gain_db: values.next()??,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_bpm_and_gains() {
        let a = parse(b"\x01\x01115.00\x00-3.257\x00-1.500\x00").unwrap();
        assert_eq!(
            a,
            Autotags {
                bpm: 115.0,
                auto_gain: -3.257,
                gain_db: -1.5
            }
        );
        assert_eq!(parse(b"\x01\x01115.00\x00"), None);
        assert_eq!(parse(b"\x02\x01"), None);
    }
}
