# Tasks

## 1. Groundwork

- [x] 1.1 `opendj-i18n` crate: `.po` reader (contexts, plurals, multi-line), language pick (setting, `OPENDJ_LANG`, system), `tr!`; bundled translations in `crates/ui/build.rs`; `crates/app/translations/` with the template and the Spanish file; language applied at start
- [x] 1.2 `scripts/translations.py`: `extract` (template from `@tr` and `tr!`), `check` (files parse, placeholders match, translated and new-line counts) in CI, `pseudo` (stretched pseudo-language)
- [x] 1.3 Settings › Appearance › Theme › Language: System, English and each bundled language by its own name, "(partial)" under 80%, saved, screens switch at once

## 2. Mark the screens' text

- [x] 2.1 Decks, mixer, FX bar, waveform panels and top bar
- [x] 2.2 Browser: rail, tree, track list, side panel, filters, menus, Health
- [x] 2.3 Settings pages
- [x] 2.4 Dialogs, tours, welcome, tasks, export and the rest
- [x] 2.5 Jam, instruments, Groove Box, Session and plugin panels

## 3. Mark text made in Rust

- [x] 3.1 Menus (`app_menu.rs`, the native Mac menu)
- [x] 3.2 Status lines, dialogs and errors

## 4. Spanish

- [x] 4.1 Glossary (`translations/es/GLOSSARY.md`): terms kept in English and the Spanish chosen for the rest
- [ ] 4.2 Full Spanish translation, marked Beta in Settings
- [ ] 4.3 Fit check: pseudo-language and Spanish screenshots of the main layouts at 1280x720 and 1920x1080, clipped labels shortened
- [ ] 4.4 Native-speaker findings from issue #1852 worked in; Beta mark dropped

## 5. Contributors

- [x] 5.1 "Translating openDJ" page in the developer docs and a "New language" issue template

## 6. Docs

- [x] 6.1 Starlight locales with Spanish at `/docs/es`, language picker, English fallback
- [x] 6.2 Introduction, Install and the getting-started pages in Spanish
- [x] 6.3 The app's Help links open the page in the app's language where it exists

## 7. Brazilian Portuguese

- [x] 7.1 Glossary (`translations/pt_BR/GLOSSARY.md`) and full translation, marked Beta in Settings
- [ ] 7.2 Native-speaker findings from issue #1959 worked in; Beta mark dropped

## Workflow follow-up

- Archive the change once its last PR is merged, so the main specs take its requirements.
