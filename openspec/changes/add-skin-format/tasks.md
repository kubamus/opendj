# Tasks

## 1. Groundwork

- [x] 1.1 Token table in Rust with every `Theme` colour's Dark and Light values; `Theme` colours become `in` properties set from it; Appearance applies Dark or Light through the table; screenshots show Dark and Light unchanged
- [x] 1.2 Remaining colour literals in `.slint` files onto tokens (accent, controller editor, instrument deck, preferences, session and the rest), apart from the ones kept on purpose
- [x] 1.3 Base colours: token rules derived from about 15 base colours (accent rules included), Dark and Light written as bases plus rules with pinned values where needed; screenshots unchanged
- [x] 1.4 Style values for the shared controls in `Theme` (radius, power ring width, arc width, pill fill, font size steps) in the token table; the hard-coded corner radii move onto them; screenshots unchanged

## 2. Skins

- [x] 2.1 Skin loader: `Skins/` folders and `.opendjskin` zips, `skin.toml` manifest and scheme files over a Dark or Light base, unknown names reported; read at start and when the window regains focus
- [x] 2.2 Settings › Layouts › Appearance: preferred skins for Dark, Light, High contrast dark and light with previews and warnings, Match system across them, Make a copy (every token plus tweaks, shows the folder), saved and restored
- [x] 2.3 My tweaks: `my-tweaks.toml` for all skins or one, reset per value, Brightness/Contrast/Tint sliders, the accent picker writing into it
- [x] 2.4 Inspect skin mode (token names and values under the pointer, click to copy) and safe start (Shift at launch, `--default-skin`)
- [x] 2.5 Coverage: Controller Editor, mini player and Slint text fields on tokens; phone remote pages follow base appearance and accent
- [x] 2.6 JSON Schema for `skin.toml` and scheme files and the token reference page, both generated from the token table (CC0); `opendj skin validate` with contrast, licence and renamed-token checks
- [x] 2.7 Two or three original sample skins bundled
- [x] 2.8 User guide: Skins page in website/docs (format, base colours, tweaks, inspect, validate, token reference), linked from layouts.md

## Workflow follow-up

- Archive the change once its last PR is merged, so the main specs take its requirements.
