//! The token table gives every colour exactly as theme.slint computed it
//! before the table existed, in Dark and Light and with five accents
//! (tests/builtin-colors.toml). Base colours and other rewrites of
//! tokens.toml must keep this passing, so Dark and Light don't change.

#[test]
fn builtin_colors_unchanged() {
    let want: toml::Table = include_str!("builtin-colors.toml").parse().unwrap();
    let table = opendj_skin::builtin();
    let mut diffs = Vec::new();
    for (case, colors) in &want {
        let (look, acc) = case.split_once('-').unwrap();
        let accent = opendj_skin::parse_color(&format!("#{acc}")).unwrap();
        let got = opendj_skin::resolve(table, look == "light", accent);
        // Tokens added since the fixture was taken are checked by their own tests.
        for (i, name) in opendj_skin::NAMES.iter().enumerate() {
            let Some(w) = colors.get(*name) else { continue };
            let w = opendj_skin::parse_color(w.as_str().unwrap()).unwrap();
            if got[i] != w {
                diffs.push(format!("{case} {name}: {:?} != {w:?}", got[i]));
            }
        }
    }
    assert!(
        diffs.is_empty(),
        "{} differ:\n{}",
        diffs.len(),
        diffs.join("\n")
    );
}
