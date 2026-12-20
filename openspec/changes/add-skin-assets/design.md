# Design

## Icons

- One SVG file per icon in `crates/app/ui/icons/`, named after what it means (`play`, `cue`, `sync`, `loop`, `headphones`, `settings`, `search`), not where it sits. An icon used in several places has one name. A script lists the names into the token reference with a picture of each.
- An `Icons` global holds an `image` property per name, defaulting to the built-in file with `@image-url`. Places draw `Image { source: Icons.play; colorize: <the colour token used there today>; }`, so the colour stays a theme token and an icon a skin replaces still follows the scheme.
- Built-in icons are drawn on a 24-unit grid with round caps and joins, one stroke width, so a skin's set can match them. A skin icon that isn't square is drawn fitted, with a warning.
- Moving the inline paths to files is checked by screenshots of every window before and after (no pixel differences beyond antialiasing).

## Loading

- On skin change, openDJ reads the skin's `icons/*.svg` with `slint::Image::load_from_svg_data` (zips are read in memory, as schemes are) and sets the matching `Icons` property; names the skin leaves out get the built-in image back.
- Skin icons are one colour, drawn white, and take the theme token of the place they're drawn in, like the built-in ones. A list of icons kept in their own colours would need every place that draws an icon to know its name; it waits until a skin needs it.
- Before loading, each SVG is checked: under 256 KB, parses with usvg, and has no `<script>`, `<foreignObject>`, animation elements, event attributes or `href` outside the file (`#id` only). A failing file is skipped with a `file:line` warning.
- Knob, fader and jog faces work the same way through a `Faces` global of image properties; with none set (an empty image) the controls draw as today. Faces keep their own colours. A knob face is drawn pointing straight up (the middle of its sweep) and turned to the value; the jog ring turns with the record, the jog centre stays still. Arcs, the jog progress ring and fader tracks stay built in.
- Fonts are registered with the fontique collection the app already uses for its own font (`ui_font.rs`), after a licence check (OFL-1.1 or Apache-2.0 in the manifest's `license`, or a licence text in `fonts/` that is the SIL Open Font License or Apache License), once per file and under 4 MB each. The numbers font goes through the same tabular-digits step as openDJ's font, under a family name of its own (`openDJ Numbers <skin id>`); a monospaced font is renamed only. Every readout draws with `Theme.number-font`; the interface with `Theme.font-family`.

## Package

```
Midnight.opendjskin
  skin.toml
  schemes/dark.toml
  icons/play.svg          replaces the built-in "play" icon
  knobs/face.svg
  faders/cap.svg
  faders/crossfader-cap.svg
  jog/center.svg
  jog/ring.svg
  fonts/Chivo-Regular.ttf
```

```toml
# skin.toml (additions)
[fonts]
ui = "Chivo"
numbers = "Chivo Mono"
```

## Steps

1. Name every icon and move it to an SVG file behind `Icons`, with no visible change.
2. Skin icons: loading, checks, fallbacks, Inspect.
3. Control faces: knobs, faders, crossfader, jog.
4. Fonts.
5. Validate, schema, reference, gallery, sample skin, guide.
