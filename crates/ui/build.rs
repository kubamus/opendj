fn main() {
    // A new language folder is picked up without touching a .slint file.
    println!("cargo:rerun-if-changed=../app/translations");
    // The .slint files stay with the app in crates/app/ui; this crate only
    // compiles them. slint-build reruns this when any imported file changes.
    slint_build::compile_with_config(
        "../app/ui/main.slint",
        slint_build::CompilerConfiguration::new()
            .with_style("fluent-dark".into())
            // The words marked @tr("…") are translated from
            // ../app/translations/<lang>/LC_MESSAGES/opendj-ui.po, bundled
            // into the build. No default context: a line reads the same
            // in whichever component uses it, and the text made in Rust
            // (crates/i18n) shares the file.
            .with_bundled_translations("../app/translations")
            .with_default_translation_context(slint_build::DefaultTranslationContext::None),
    )
    .expect("compile default skin");
}
