# Tasks

## 1. Built-in icons

- [x] 1.1 Name every icon and move its inline path to `crates/app/ui/icons/<name>.svg`, drawn through an `Icons` global with the colour token it uses today; screenshots before and after match
- [x] 1.2 Icon names listed in the token reference with a picture of each

## 2. Skin assets

- [x] 2.1 Skin icons by name from `icons/` in the theme's colours, SVG checks (size, scripts, animation, outside links), fallback to built-in
- [x] 2.2 Knob face, fader and crossfader caps, jog centre and ring from `knobs/`, `faders/`, `jog/`
- [x] 2.3 Fonts from `fonts/` for the interface and numbers, open licences only, tabular digits for numbers
- [x] 2.4 Inspect shows the name of the icon under the pointer

## 3. Checking and sharing

- [x] 3.1 `opendj skin validate`, the JSON Schema and skin-wasm check assets; the gallery shows the layers a skin uses and draws its icons
- [x] 3.2 An original sample skin with its own icons, knob face and number font; the Skins guide covers assets
