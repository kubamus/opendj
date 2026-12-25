//! Lists the languages in crates/app/translations, so a new language
//! folder needs no code: `<lang>/LC_MESSAGES/opendj-ui.po` is the same
//! file Slint bundles for the screens (see crates/ui/build.rs).

use std::fmt::Write as _;
use std::path::PathBuf;

fn main() {
    let root =
        PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("../app/translations");
    println!("cargo:rerun-if-changed={}", root.display());
    let mut found: Vec<(String, PathBuf)> = std::fs::read_dir(&root)
        .expect("crates/app/translations exists")
        .filter_map(Result::ok)
        .filter_map(|dir| {
            let po = dir.path().join("LC_MESSAGES").join("opendj-ui.po");
            po.exists()
                .then(|| (dir.file_name().to_string_lossy().into_owned(), po))
        })
        .collect();
    found.sort();
    let mut out = String::from("pub(crate) static BUNDLED: &[(&str, &str)] = &[\n");
    for (code, po) in &found {
        println!("cargo:rerun-if-changed={}", po.display());
        let po = po.canonicalize().unwrap();
        writeln!(
            out,
            "    ({code:?}, include_str!({:?})),",
            po.display().to_string()
        )
        .unwrap();
    }
    out.push_str("];\n");
    let dest = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("bundled.rs");
    std::fs::write(dest, out).unwrap();
}
