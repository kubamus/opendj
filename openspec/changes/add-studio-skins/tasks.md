# Tasks

## 1. Skin crate

- [x] 1.1 `studio-tokens.toml` and `scripts/skin_tokens.py` writing Studio's `theme.slint` defaults, `apply_studio_theme!`, the schema and the token reference
- [x] 1.2 Resolver, scheme parser and checker take the app's token table and base map; Studio's contrast pairs; `base = "light"` refused for Studio

## 2. Studio

- [x] 2.1 Studio's colour literals onto tokens; `Theme` set from Rust at start
- [x] 2.2 Skins from `Skins/` (`app = "studio"`), choice in `studio.json`, rescan on focus, File › Skin submenu, a CC0 sample

## 3. Checking and sharing

- [x] 3.1 `opendj skin validate` and the gallery check Studio skins; Studio tag and `app` filter on opendj.app; openDJ's Get skins lists only openDJ skins
- [x] 3.2 User guide: Studio skins
