//! Serato stores colours other than it shows them. Tables from Mixxx's
//! `src/util/color/predefinedcolorpalettes.cpp` and `src/track/serato/
//! color.cpp`, after Holzhaus/serato-tags' `docs/colors.md`.

/// What Serato stores for "no colour".
const NONE: u32 = 0xFFFFFF;

/// The hot cue colours Serato stores (its old Serato DJ Intro palette),
/// in its pad colour menu's order.
const HOT_CUE_STORED: [u32; 18] = [
    0xCC0000, 0xCC4400, 0xCC8800, 0xCCCC00, 0x88CC00, 0x44CC00, 0x00CC00, 0x00CC44, 0x00CC88,
    0x00CCCC, 0x0088CC, 0x0044CC, 0x0000CC, 0x4400CC, 0x8800CC, 0xCC00CC, 0xCC0088, 0xCC0044,
];

/// The same colours as Serato DJ Pro shows them on its pads.
const HOT_CUE_SHOWN: [u32; 18] = [
    0xC02626, 0xDB4E27, 0xF8821A, 0xFAC313, 0x4EB648, 0x006838, 0x1FAD26, 0x8DC63F, 0x2B3673,
    0x1DBEBD, 0x0F88CA, 0x16308B, 0x173BA2, 0x5C3F97, 0x6823B6, 0xCE359E, 0xDC1D49, 0xC71136,
];

/// A hot cue's colour as Serato DJ Pro shows it, from the stored one; a
/// colour from outside Serato's menu is kept as it is.
pub fn hot_cue(stored: u32) -> Option<u32> {
    let c = self::stored(stored)?;
    Some(
        HOT_CUE_STORED
            .iter()
            .position(|&s| s == c)
            .map_or(c, |i| HOT_CUE_SHOWN[i]),
    )
}

/// A stored colour as it is, or None for Serato's "no colour".
pub fn stored(rgb: u32) -> Option<u32> {
    (rgb & 0xFFFFFF != NONE).then_some(rgb & 0xFFFFFF)
}

/// The track colour Serato's library shows, from the one stored (the
/// colour picker's), or None for no colour.
pub fn track(stored: u32) -> Option<u32> {
    match stored & 0xFFFFFF {
        NONE => None,
        0x999999 => Some(0x090909),
        0x000000 => Some(0x333333),
        c if c < 0x666666 => Some(c + 0x99999A),
        c => Some(c - 0x666666),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_as_serato_shows_them() {
        assert_eq!(hot_cue(0xCC0000), Some(0xC02626));
        assert_eq!(hot_cue(0xCC0044), Some(0xC71136));
        assert_eq!(hot_cue(0x123456), Some(0x123456));
        assert_eq!(hot_cue(0xFFFFFF), None);
        // Pink in the picker is a darker pink in the library.
        assert_eq!(track(0xFF99FF), Some(0x993399));
        assert_eq!(track(0x99FF99), Some(0x339933));
        assert_eq!(track(0xBBBBBB), Some(0x555555));
        assert_eq!(track(0x999999), Some(0x090909));
        assert_eq!(track(0xFFFFFF), None);
    }
}
