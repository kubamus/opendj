# Proposal

Planned for: **v0.9.9** (a user request, issues #1851 and #1852, 2026-12-24)

## Why

openDJ's interface is English only, and a good share of its users and testers speak Spanish or Portuguese. No text in the app can be translated today: the screens' words are literals in the `.slint` files and the status lines, menus and dialogs are literals in Rust. A fork already carries a Portuguese interface built on Slint's own translation support, which shows the approach works for this app.

Most of the work is the same whatever the language: making the text translatable. It is done once, and each later language is one file.

## What Changes

- **One file per language.** `crates/app/translations/<lang>/LC_MESSAGES/opendj-ui.po` (gettext), plus the template `crates/app/translations/opendj-ui.pot` generated from the source. English stays in the code and is the fallback: a line with no translation shows in English.
- **Screens.** Every user-facing string in the `.slint` files is marked `@tr("…")`. Slint bundles the `.po` files into the app at build time, so there are no files to ship beside the binary. Plurals use `@tr("{n} track" | "{n} tracks" % n)`; a context (`@tr("deck" => "Load")`) is added only where one English word needs two translations.
- **Text made in Rust.** A small crate, `opendj-i18n`, reads the same `.po` files (contexts, plurals and multi-line entries) and gives the app `tr!("…")` for status lines, menus, dialogs and errors. Logs, the command line and the MCP server stay English.
- **Language setting.** Settings › Appearance › Theme › Language: System (the default), English and each bundled language under its own name ("Español"). The screens switch at once; text Rust has already drawn follows on its next update. `OPENDJ_LANG` overrides the setting for testing.
- **What stays English.** Words DJs say in English (Cue, Loop, Sync, BPM, Pads, Stems, Deck, FX and the like), controller, effect and plugin names, mapping control names and track tags. Each language keeps a `GLOSSARY.md` beside its `.po` file listing the terms and the choice made for each.
- **Spanish first.** Neutral Latin American Spanish (`es`), informal "tú" where a sentence needs a person and infinitives on buttons. It ships marked Beta until native speakers have checked it in the app; a GitHub issue per language collects their findings.
- **Fit.** `scripts/translations.py pseudo` writes a stretched pseudo-language (each string about 30% longer, accented) so clipped labels show before a translator starts. Long words get a shorter translation or a tooltip, never a smaller font.
- **Checks.** `scripts/translations.py check` runs in CI: every `.po` file parses and each translation keeps the `{}` placeholders of its English line. Lines that are new in English are counted in the job's summary and never fail it, and a pull request that adds or changes text does not have to touch the translation files: `scripts/translations.py extract` brings the template and every language file in step with the source, run before translating and before a release. That keeps two pull requests that both add text from colliding on generated files.
- **Contributors.** A "Translating openDJ" page in the developer docs and a "New language" issue template. A new language needs no code: its folder appears in Settings once it exists, marked "(partial)" under 80% translated.
- **Docs.** Starlight's i18n: English stays at `/docs/…`, Spanish at `/docs/es/…` with a language picker. The Introduction, Install and getting-started pages come first; the rest fall back to English with Starlight's note. The app's Help links open the Spanish page where there is one.

## Not in this change

Portuguese (Brazil), a hosted translation site (Weblate), the opendj.app landing pages, the generated controller pages, right-to-left languages, openDJ Studio and the tablet app. The strings from the Portuguese fork can be imported once the marking is done.

## Impact

- `crates/ui/build.rs` (bundled translations), new `crates/i18n`, `crates/app/translations/`, `scripts/translations.py`, CI.
- Every `.slint` file under `crates/app/ui` gets `@tr` around its text, area by area in short pull requests, because other work edits the same files.
- Rust files that make on-screen text (`app_menu.rs`, status lines, dialogs).
- `website/docs` (locales, Spanish pages, the Translating page).
