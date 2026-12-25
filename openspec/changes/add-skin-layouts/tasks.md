# Tasks

## 1. Bands

- [x] 1.1 The built-in 2-Deck layout drawn from a bands model (`Layout` global), with no visible change; screenshots before and after
- [x] 1.2 The other built-in layouts on the same model

## 2. Layout files

- [x] 2.1 `layouts/*.toml` parsed and checked in `crates/skin` (base, bands, heights, deck and mixer styles, options), with file:line warnings
- [x] 2.2 Skin layouts in the layout menu, under the DJ's layouts (the menu is where layouts are chosen; there is no Settings › Layouts page); band order, show and height applied; safe start skips them

## 3. New bands

- [x] 3.1 Sampler strip band (8 or 16 slots)
- [x] 3.2 Mic strip band
- [x] 3.3 FX bar as a band that can sit above the waveforms, shown and hidden from the top bar (its BEAT FX tab, which sits across the line above it, hides when the decks aren't above it)

## 4. Part styles

- [x] 4.1 Pads as solid colour bars, with or without cue times
- [x] 4.2 Deck header buttons chosen by the layout (Key sync, Beat sync, Master)
- [x] 4.3 Transport rings beside the jog, BPM inside the jog, tempo fader beside the jog
- [x] 4.4 Mixer knob rows chosen by the layout (2-Deck mixer: gain and the four side knobs)
- [x] 4.5 Tempo fader at the edge with its range under it (`tempo = "edge-range"`)

## 5. Options and sharing

- [x] 5.1 Typed layout options in Settings › Appearance
- [x] 5.2 `opendj skin validate`, JSON Schema, skin-wasm and gallery cover layouts
- [x] 5.3 Skins guide and `website/skins/llms.md` cover layouts; an original sample layout
