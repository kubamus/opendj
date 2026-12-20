# Design

## Decisions (2026-12-06)

- The word is **Skins**, as in VirtualDJ and Mixxx.
- Skins that ship with openDJ, and skins listed by openDJ, have original looks. Some may come later as add-ons, but none modelled on another DJ app.
- openDJ Studio gets its own skins in the same format (`app = "studio"`), because most of its widgets differ from openDJ's.
- Colour scheme files (issue #921) are the first part of this change, not a format of their own.
- After comparing REAPER, Kodi, BetterDiscord/Vencord, VS Code, Zed, Obsidian, Ableton Live and Winamp, v1.0 also gets base colours, light/dark pairs with preferred skins, My tweaks, Inspect, stable token names with a reference page, safe start, and every native window covered.

## Principles

1. **Override, never copy.** Every skin starts from Dark or Light (and, from layer 4, a built-in layout) and lists only what it changes, so openDJ updates reach old skins.
2. **One action language.** From layer 4, buttons and menus in a skin run openDJscript, the same lines keyboard shortcuts and controller mappings use.
3. **Parts, not pixels.** Skins place and style openDJ's real parts (deck waveform, pads, jog, mixer strip, library), so a skin never loses a feature. Waveforms and jogs stay native GPU drawing, styled by tokens.
4. **Typed and checked.** Every file has a JSON Schema; `opendj skin validate` reports problems with their line before a skin loads.
5. **Safe to share.** Skins hold no programs.
6. **Versioned.** `skin_api` in the manifest. A renamed token or part keeps its old name as an alias for one major version, and the validator warns.

## Package

```
Midnight.opendjskin            zip, or a plain folder in Skins/
  skin.toml                    manifest and options
  schemes/dark.toml            colour and style token overrides
  schemes/blue.toml
  previews/dark.png            shown in Settings
  icons/play.svg               layer 3: replaces the built-in icon of that name
  knobs/face.svg               layer 3
  fonts/Inter-Tabular.ttf      layer 3, OFL fonts only
  layouts/performance.toml     layer 4
  widgets/phase_meter.slint    layer 5
```

## Layers

| Layer | What a skin can change | Change |
| --- | --- | --- |
| 1 Colours | Any `Theme` colour token by name, deck and cue colours, the accent | add-skin-format (v1.0) |
| 2 Style | Corner radius, ring and arc widths, pill fill, font size steps | add-skin-format (v1.0) |
| 3 Assets | Icons, knob faces, fader caps, jog rings and fonts by slot name, with built-in fallbacks | later change (v1.x) |
| 4 Layouts | Start from a built-in layout, then show, hide, move or resize parts in named slots; buttons run openDJscript; typed options shown in Settings | later change (v1.x), building on add-layout-customization |
| 5 Widgets | `.slint` files loaded with `slint-interpreter`, using only a small public skin API (Deck, Mixer, Library and FX globals plus openDJscript) | after 1.0 |

## Files

```toml
# skin.toml
id = "io.github.someone.midnight"
name = "Midnight"
version = "1.2.0"
author = "someone"
license = "CC-BY-SA-4.0"
skin_api = 1
app = "opendj"
base = "dark"
schemes = ["schemes/dark.toml", "schemes/blue.toml"]
previews = ["previews/dark.png"]

# Options are read from layer 4 on; layers 1-2 ignore them.
[options.show_fx]
label = "FX panel"
type = "bool"
default = false
```

```toml
# schemes/blue.toml
name = "Blue"
base = "dark"
appearance = "dark"

[base-colors]          # about 15; every other token is derived from these
background = "#0d0f14"
panel = "#14161c"
text = "#e8eaf0"
accent = "#5aa0ff"

[colors]               # optional: any full token name, applied last
list-selection = "#2f5fa8"

[style]
radius = 2
arc-width = 1.5
```

- Token names are the `Theme` property names in `crates/app/ui/theme.slint`. The token table in Rust is the one list of them; the JSON Schema and **Make a copy** are generated from it, so they can't drift.
- A scheme's `base` can differ from the skin's (a skin can have a dark and a light scheme).
- Unknown names, wrong value types and bad colours are warnings: the rest of the scheme applies.
- If the chosen skin is gone at start, openDJ falls back to the built-in Dark or Light for that appearance.
- The accent picker still works on top of a skin: a picked accent wins over the scheme's, and **Skin accent** goes back to it.

## Base colours and derived tokens

- There are 17 base colours: `background`, `panel`, `raised`, `line`, `text`, `muted-text`, `accent`, `selection`, `cue`, `deck-1` to `deck-4`, `good`, `warning`, `danger` and `waveform-bg`. Each sets one token (`BASES` in `crates/skin/src/base.rs`).
- Every token written as a plain colour follows the base nearest to it in the built-in look: greys by OKLCH lightness, colours by hue (within 30°). When a scheme moves that base, the token moves by the same step in OKLCH (lightness by the base's change; a grey takes on the new base's colour cast, a colour turns with the base's hue). Tokens written as another token, `mix` or `alpha` are worked out again from the moved values; the accent's shades follow the accent through `tint`, as in add-accent-color.
- Colours with a fixed meaning never move: waveform bands, stem colours, controller light swatches, the instrument scope, Settings' pictures and key up/down. Black and white veils (shadows, scrims) stay too.
- A token whose base keeps its built-in value comes back exactly as built in, so Dark and Light don't change by a pixel (tested).
- Order: base, scheme base colours, derived tokens, scheme `[colors]`, then My tweaks.

## Style values

- `crates/skin/style.toml` lists them: `radius`, `pad-radius`, `small-radius` and `glow-blur` and the four font size steps in pixels, and three scales where 1 is the built-in look: `roundness` (every other corner, through `Theme.corner()`), `arc-width` (knob arcs and rings) and `ring-width` (round buttons' rings). Circles drawn as half their size stay circles.
- A pill's fill is its colour (`pill`, `pill-hover`): a skin wanting outlined pills sets those transparent.

## My tweaks

- One file, `Skins/my-tweaks.toml`, with `[all]` for every skin and `["<skin id>"]` sections for one skin; each holds `[base-colors]`, `[colors]` and `[style]` like a scheme. Settings edits it; a value set to `"default"` goes back to the skin's.
- Brightness, Contrast and Tint (hue and amount) apply to the final colours, except deck, cue and waveform colours, which only follow Brightness.
- The accent picker writes the accent in `[all]`. The accent saved before My tweaks existed moves there at start; removing it from My tweaks brings back the skin's accent.
- Sliders: brightness and contrast -1..1 (lightness ±0.15, contrast around mid-grey ×1.5 at most, in OKLCH), tint hue in degrees and amount 0..1 (leans a and b towards the hue). Settings edits `[all]` or the section of the skin in use (`[builtin]` for the built-in look), lists each changed value with × to reset it, and has Reset and Edit file. A drag shows each step and saves at its end.

## Preferred skins

- Settings keeps four choices: Dark, Light, High contrast dark, High contrast light, each a skin and scheme (defaults: built-in Dark and Light; the high-contrast slots fall back to them).
- Match system picks Dark or Light from the OS, and the high-contrast slot when the OS asks for more contrast. (macOS Increase contrast; other systems don't say, so the high-contrast slots apply there only once a way to ask is added).
- They sit on Settings › Appearance › Theme as four cards, each drawn small in the chosen scheme's own colours (no preview pictures needed), with the skins found listed under them (name, author, licence, schemes, warnings, Show). A high-contrast slot offers Same as Dark/Light, Built-in, or any scheme on that base.
- **Make a copy** writes the look in use, every token and style value, as a new skin folder (`My Dark`, `<skin> copy`), chooses it for that appearance and shows it in the file manager.

## Inspect

- Settings › Appearance › Skins has **Inspect skin**; it closes Settings and lays a crosshair over the window. A small card beside the pointer shows the colour under it and the tokens set to exactly that colour (or the nearest few, marked ≈, where something is drawn over a blend); a click copies them as `name  #rrggbb` lines; Esc or Done ends it.
- It reads a picture of the window (Slint's `take_snapshot`) taken when it starts and after each click, against the colours last set; nothing runs while it is off.

## Safe start

- Holding Shift while openDJ starts (macOS and Windows), or `opendj --default-skin` (every system), opens with the built-in look and no tweaks, with a note in Settings; the saved choices are kept for the next normal start.

## Coverage

- Every native window reads `Theme`: main window, Settings, dialogs and the Controller Editor live in the main window; the mini player and karaoke windows have their own `Theme` and take the main window's look when they open and whenever it changes.
- Text fields use the app's own `LineEdit` (`line_edit.slint`) drawn from the `field`, `field-active`, `field-border` and `field-hint` tokens. std-widgets' `Palette` can't be set beyond dark or light, so it can't carry a skin.
- The phone remote pages get the base appearance and the accent only, pushed as a `look` event (`{"light", "accent"}`).

## Samples

- Three original sample skins come built in (`crates/skin/samples`, CC0): Ember (dark, orange), Paper (light, ink blue, rounder) and Nocturne (dark, mint, with a high-contrast scheme). They list with the installed skins; their **Copy** button writes an editable copy into `Skins/`, which then takes the sample's place (same id).

## Loading

- At start and when the window regains focus, openDJ lists `Skins/`: folders with a `skin.toml`, and `.opendjskin` zips (read in memory, never unpacked).
- A zip over 20 MB, or a file in it with `..` or an absolute path, is refused with a warning.
- Rust parses the active scheme over the base table and sets every `Theme` token in one pass.
- The choice for each appearance is saved as `skin_dark` / `skin_light` (then the high-contrast pair) = `{"id": …, "scheme": …}`; a scheme whose base doesn't match that appearance is skipped. A focus change re-reads the folder only when a file in it changed.
- A skin made for a newer `skin_api` is refused; two skins with one id keep the first by file name.

## Validator

`opendj skin validate <folder or .opendjskin>` prints one line per problem, `file:line: message`, and exits 1 on errors (unreadable files, missing `id`, `name`, `license` or `skin_api`) and 0 on warnings only. Warnings: unknown token or field, a renamed token (with its new name), wrong type, text under 4.5:1 against its background, a preview over 2 MB. The same check runs when Settings loads a skin.
