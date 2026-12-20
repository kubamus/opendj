# Proposal

Planned for: **v2.0** with openDJ Studio (add-opendj-studio). A user request, issue #1455, 2026-12-07. Builds on add-skin-format, which reserves `app = "studio"` for Studio skins.

## Why

openDJ's skins reach every openDJ window, but openDJ Studio still draws a fixed theme: 19 colours in its own `Theme` and about 100 colour literals in its `.slint` files. Studio's widgets (track list, clip slots, arrangement, piano roll) differ from openDJ's, so it needs tokens of its own, but nothing else about the format has to change: the same manifest, the same 17 base colours, the same folder, checker and gallery.

## What Changes

- **Studio tokens:** `crates/skin/studio-tokens.toml` lists every Studio colour with its Dark value; `scripts/skin_tokens.py` writes the defaults into Studio's `theme.slint`, the setter macro and the token reference, as it does for openDJ. Studio's colour literals move onto tokens (a few fixed ones stay, such as the piano roll's white keys).
- **The same base colours:** Studio maps the 17 base colours onto its own tokens, and every other Studio colour follows the nearest base exactly as openDJ's do, so a short scheme restyles all of Studio.
- **Picking a skin in Studio:** Studio reads `Skins/` for skins with `app = "studio"` (folders, `.opendjskin` zips and its own sample), saves the choice in `studio.json`, and picks it up again when its window regains focus. Studio's File menu gets a Skin submenu with Built-in and each skin and scheme found, and Show Skins Folder. Studio's accent follows the scheme's accent, else lilac.
- **Checking:** `opendj skin validate` checks a Studio skin against Studio's tokens, with Studio's own contrast pairs. The JSON Schema accepts Studio token names, and the token reference lists them on their own page.
- **One sample:** an original Studio sample skin, CC0, comes with Studio.
- **Gallery:** Studio skins upload like any other and get a Studio tag. openDJ's Get skins lists only openDJ skins; Studio skins can be filtered on opendj.app.

## Capabilities

### Modified Capabilities

- `app-layout`: Studio skins

## Out of Scope

- A Light appearance for Studio (Studio is Dark only; a Studio scheme with `base = "light"` is refused with a warning).
- Get skins and My tweaks inside Studio; Studio skins come from the folder, the gallery's download button or an openDJ copy for now.
- Layers 3-5 (icons, layouts, widgets).

## Impact

- `crates/skin`: a second token table and the resolver, checker and scheme parser taking the app's table.
- `crates/studio`: tokens in place of literals, a skin module and a Skin menu.
- `website/functions/api/skins`, `website/skins`: a Studio tag and an `app` filter.
- Docs: the Skins guide and token reference.
