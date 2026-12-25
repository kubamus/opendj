---
title: Skins
---

A skin changes how openDJ looks: its colors, its corners and the weight of
its knob arcs and rings. The layout stays the same. A skin is a few small
text files, so anyone can make one, share it, and keep it in version
control. Skins never run code.

## Theme and Skins

**Settings › Appearance** has two tabs for how openDJ looks:

- **Theme** is yours, whatever the skin: **Appearance** (Dark, Light or
  **Match system**), **Accent color**, **Interface scale** and **Splash
  screen** (the logo and each startup step while openDJ opens; on by
  default). A skin never changes these.
- **Skins** is where you pick a skin, adjust it a little, get more, and
  make your own.

One skin covers both appearances: it comes with a Dark side and a Light
side, and Appearance picks which one shows. A skin made for only one side
still loads; switching Appearance then leaves it as it is.

**Accent color** starts on **Skin's accent**, the color the skin in use
comes with. Pick another and it stays when you change skins; pick
**Skin's accent** again to follow the skin.

## Picking a skin

The **Skins** tab starts with **Current skin**: a picture of the skin in
use, its name and what it brings (only colors, or icons, a font, control
faces and layouts too). openDJ's own look is called **openDJ**.

**Adjust skin**, at the bottom right of that card, opens:

- **Color scheme**, when the skin has more than one for the appearance
  showing (a skin can have several Dark ones, say Blue and Amber).
- **Brightness**, **Contrast**, **Tint** and **Tint amount**, which change
  the skin a little without editing it (see [Adjusting a skin](#adjusting-a-skin)).
- The options of the skin's layout, if it has one.

**Your skins** lists every other skin you have, each with a picture, its
name and what it brings. **openDJ** is always first while another skin is
in use, so going back is one click. **Load** switches to a skin at once:
it keeps your accent and adjustments, shows the skin's color scheme for the
appearance in use, and, if the skin has layouts, switches to the one made
for the number of decks you use (else its first). openDJ remembers the
skin when it restarts.

**Uninstall** moves a skin you added to the Trash; if it is in use, openDJ
loads **openDJ** first. The samples that come with openDJ can't be
uninstalled. Five come with it:

- **Ember**: warm charcoal with an orange glow and squarer corners, and
  Ember Light.
- **Paper**: warm off-white with ink blue and rounder corners, and Paper
  Night.
- **Nocturne**: deep navy with mint, Daybreak for Light, and **Nocturne
  High Contrast**.
- **Circuit**: graphite and lime with its own squared-off icons, notched
  knobs and Share Tech Mono readouts, to show what a skin's icons, faces and
  fonts can do.
- **Mono**: plain greys with a white accent and flat corners, Mono Light,
  and **Mono High Contrast**.

More of openDJ's own skins (Moss, Glacier, Tape, Phosphor and Sakura) are
in the gallery, to install from there.

To install a skin by hand, put its folder or its `.opendjskin` file in the
Skins folder (**Make your own skin › Skins folder**). openDJ looks again
whenever its window comes back to the front, so a skin you add or edit
shows without a restart.

## Getting skins from the gallery

[opendj.app/skins](https://opendj.app/skins/) is the gallery of skins DJs
share. Each skin has a page with its schemes drawn in Dark and Light, its
base colors, stars and comments.

In openDJ, **Get more skins** beside **Your skins** opens the gallery over
the Skins tab. openDJ asks opendj.app for nothing until you open it. Each
skin shows a large picture, chips for what it brings (**Full skin** or
**Colors**, **Dark + Light** or **Dark only**, **High contrast**, **Icons**,
**Font**, **Knob faces**, **4-Deck layout** …), its description, author,
stars, downloads and when it was last updated. Search, or sort by
**Popular**, **New** or **Updated**. The buttons on the right:

- **Install** puts the skin in your Skins folder as `<name>.opendjskin`,
  checked first like `opendj skin validate`, and loads it.
- **Preview** shows the skin on the whole app for now, without keeping it.
  **End preview**, **Done** or loading a skin goes back.
- **Update** shows when the gallery has a newer version of a skin you got
  there; it replaces the file. A skin you keep as a folder (your own copy)
  is never replaced.
- **Load** and **Uninstall** show for a skin you already have.
- **Page ↗** opens the skin's page on opendj.app.

**Open in openDJ** on a skin's page does the same from the browser: openDJ
comes to the front with Settings open, gets the skin and asks before
switching to it.

### If a skin goes wrong

Hold **Shift** while openDJ starts (on macOS and Windows), or start it with
`--default-skin`, and it opens with the built-in look for that run. A skin
that has been removed falls back to the built-in Dark or Light.

## Skins for openDJ Studio

openDJ Studio reads the same Skins folder. A skin for Studio says
`app = "studio"` in its `skin.toml`; openDJ lists only its own skins and
Studio only its own, so one folder holds both. **Skin** in Studio's top bar
lists **Built-in**, each Studio skin and scheme, and **Show Skins Folder**.
Studio comes with one sample, **Ink**: blue-black with a coral accent.

A Studio scheme uses the same `[base-colors]` as an openDJ one, except
the deck colours, which Studio doesn't have. Its `[colors]` take Studio's
token names, listed under openDJ Studio in the
[token reference](../dev/skin-tokens.md). Studio is Dark only for now, and
of `[style]` it reads `radius`. Studio picks up an edited scheme within two
seconds, and `opendj skin validate` checks a Studio skin against Studio's
tokens.

## Adjusting a skin

**Adjust skin** changes the skin in use a little without editing it:

- **Brightness** and **Contrast** move every color lighter or darker, and
  further from or nearer to mid grey.
- **Tint** leans every color towards a hue, by **Tint amount**.

**Background** and **Logo** work with any skin, openDJ's own look too:
keep the skin's picture or logo, pick **Use my own…** for a file of yours
(it stays where it is on your computer), or **None**. **Where** puts the
picture behind the decks (the library shows it faintly), the whole window
or the library; **Fit** fills, tiles or centres it; **Dim** and **Blur**
calm it down. The logo shows in **Empty jogs** and **Empty decks** (the
cover box); the top bar keeps openDJ's logo.

Deck, cue and waveform colors only follow Brightness, so decks keep their
colors. **Reset** clears them. The changes are kept per skin in
`my-tweaks.toml` in the Skins folder, where any color can also be changed
by name as in a scheme, and they stay when a skin is updated.

## Making a skin

**Make your own skin**, folded at the end of the Skins tab, has the tools
for making skins: **Make a copy**, **Inspect skin**, **Skins folder**, a
copy button for each sample, the **High contrast** pickers, any problems
openDJ found in your skins, and the **Skins guide**, **AI skin guide** and
**Share a skin** buttons.

The quickest start is **Make a copy**: it writes the look you have now,
every color and style value, into a new skin in the Skins folder. Edit its
files in any text editor and switch back to openDJ to see each change.

A skin is a folder (or the same folder zipped and renamed `.opendjskin`)
holding a `skin.toml` and one or more scheme files:

```
Sunset/
  skin.toml
  schemes/sunset.toml
  previews/sunset.png      (optional)
```

`skin.toml` says what the skin is:

```toml
#:schema https://opendj.app/schema/skin/1/skin.json
id = "dana.sunset"          # never changes, even when the name does
name = "Sunset"
version = "1.0.0"
author = "Dana"
license = "CC-BY-4.0"       # an SPDX licence id
skin_api = 1
base = "dark"               # "dark" or "light"
schemes = ["schemes/sunset.toml"]
previews = ["previews/sunset.png"]
```

A scheme starts from Dark or Light (the skin's `base`, or its own) and
changes only what it names. Most skins need only the **base colors**: the
other 400-odd colors follow the base color nearest to them, so lists,
pills, menus, borders and text shades all move together.

```toml
#:schema https://opendj.app/schema/skin/1/scheme.json
name = "Sunset"

[base-colors]
background = "#120e0c"
panel = "#1d1613"
raised = "#28201b"
line = "#3a2d26"
text = "#f6ece6"
muted-text = "#b8a69b"
accent = "#ff8a4c"
selection = "#8a4523"
deck-1 = "#ffb347"
deck-2 = "#ff6b6b"
deck-3 = "#ffd166"
deck-4 = "#f78fb3"
waveform-bg = "#0c0908"

[colors]
knob-arc = "accent"                 # another token
card = "mix(panel, raised, 0.5)"    # half way between two
border = "alpha(text, 0.12)"        # a token, see-through

[style]
roundness = 0.4     # 1 is the built-in corners, 0 square
arc-width = 1.2     # knob arcs, 1 is the built-in width
```

The base colors are `background`, `panel`, `raised`, `line`, `text`,
`muted-text`, `accent`, `selection`, `cue`, `deck-1` to `deck-4`, `good`,
`warning`, `danger` and `waveform-bg`. `[colors]` changes any single
color by its token name, and `[style]` sets corners (`radius`,
`pad-radius`, `small-radius`, `roundness`), `arc-width`, `ring-width`,
`glow-blur` and the font size steps. [Skin tokens](../dev/skin-tokens.md)
lists every name with its built-in Dark and Light value.

A skin can have several schemes; each scheme file names itself with
`name`, and may set its own `base`. Give a skin at least one Dark and one
Light scheme: Appearance is an accessibility choice, and a skin with only
one side gets a warning from `opendj skin validate` and the gallery (it
still loads, and shows that side in both). More schemes on a side show in
**Adjust skin › Color scheme**; a scheme with "contrast" in its name can be
picked for the computer's high-contrast mode under **Make your own skin ›
High contrast**.

A scheme can also give the waveforms their band colors:

```toml
[waveform]
low = "#0050e0"
mid = "#f8a000"
high = "#f0e8d0"
```

They show as **Skin** under **Wave** in the top bar, beside the built-in
colors for **RGB** and **3-Band**, and are picked for you the first time you
pick the skin. Pick any other colors there afterwards and openDJ keeps your
choice. A band the scheme leaves out keeps the built-in color.

### Icons

The sample skin **Circuit** (Settings › Appearance › Skins) uses every
kind of asset below: its own icons, a knob face and a font for readouts.
Copy it to see how the files are laid out.

A skin can bring its own icons: put `icons/<name>.svg` in it, named after
the built-in icon it replaces (`icons/play.svg` replaces every play icon).
Every icon the skin leaves out stays built in. [Skin icons](../dev/skin-icons.md)
lists every name with its picture and the size it's drawn at.

```
Sunset/
  skin.toml
  schemes/sunset.toml
  icons/play.svg
  icons/pause.svg
```

Draw one-colour icons in white on a transparent background: openDJ colours
them from your scheme, the same way it colours its own, so they change with
the scheme. Keep each file a plain picture under 256 KB. openDJ refuses a
file with scripts, animation or links to anything outside it, keeps the
built-in icon instead, and reports the file and line.

### Control faces

A skin can also draw the knobs, faders and jog with its own pictures, one
SVG file each:

| File | Draws |
| --- | --- |
| `knobs/face.svg` | every knob's face, drawn pointing straight up (the knob's middle); it turns with the knob |
| `faders/cap.svg` | the channel and tempo faders' cap, upright |
| `faders/crossfader-cap.svg` | the crossfader's cap |
| `jog/ring.svg` | the jog's platter, turning with the record |
| `jog/center.svg` | the jog's centre, under its readouts; it stays still |

A face can name its colours instead of fixing them: write
`var(--raised)`, `var(--accent)` or any base colour or [token](/docs/dev/skin-tokens)
name, and openDJ fills in the colour of the scheme showing, so one picture
follows Dark, Light and every scheme. `var(--deck)` gives the accent for
now. A name openDJ doesn't know draws in the text colour, and
`opendj skin validate` says which. Draw them square for knobs and the jog; caps
are fitted into the space the built-in cap takes. The arcs round knobs,
the jog's progress ring and the fader tracks stay, drawn in your scheme's
colours. Leave a file out and that control keeps its built-in look. The
same checks as icons apply.

### Frames and button faces

A skin can give panels and buttons their own shapes: bevels, chamfered
corners, a hardware-style edge. Each is one SVG that openDJ stretches to
the panel's or button's size in nine slices, so its corners keep their
size and only the edges and the middle stretch. Say how wide the corners
are with `data-slice` on the `<svg>` element, in the picture's own units:
one number for all four sides, two (top and bottom, then the sides) or
four (top, right, bottom, left).

```svg
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 48 48" data-slice="14">…</svg>
```

| File | Draws |
| --- | --- |
| `frames/deck.svg` | the deck's body (under the pads, jog and transport) |
| `frames/mixer.svg` | the mixer |
| `frames/fx-slot.svg` | each effect in the FX bar |
| `frames/card.svg` | the cards in Settings |
| `frames/top-bar.svg` | the top bar |
| `frames/library.svg` | an edge round the library, drawn over it |
| `frames/waveform.svg` | an edge round the waveforms, drawn over them |
| `buttons/button.svg` | plain buttons |
| `buttons/pill.svg` | lit pills (SYNC's look and the like) |
| `buttons/pad.svg` | performance pads |
| `buttons/play.svg`, `buttons/cue.svg`, `buttons/sync.svg` | the transport buttons |
| `buttons/tab.svg` | the pad mode tabs |

Each button can have `-hover`, `-on` and `-pressed` versions too
(`buttons/button-on.svg`); a missing one uses the plain face, and pressed
uses the on face. Labels and icons stay on top in your scheme's colours.
The library and waveform frames are drawn over their panel, so leave
their middle empty: rows and waves keep their own solid fill. Name
colours with `var(--token)` as for control faces so frames follow every
scheme. Leave a file out and that panel or button keeps openDJ's look.
A card's rows share one frame, each showing its part, so keep the
middle of `frames/card.svg` one flat colour. A lit button shows its `-on`
face with white or near-black text (whichever reads on your `selection`
colour), so give `-on` a `var(--selection)` fill; the deck's own colour
on lit buttons (CUE, SYNC) gives way to the face for now.
Circuit's chamfered panels and buttons are an example.

### Background and logo

A skin can bring a picture for behind the decks and a logo for empty decks:

```toml
[background]
image = "backgrounds/blossom.jpg"   # PNG or JPG, at most 3840x2160 and 8 MB
where = "decks"                      # decks (default), window or library
fit = "fill"                         # fill (default), tile or center
dim = 0.35                           # 0 to 1: darker on dark schemes, lighter on light ones
blur = 0.2                           # 0 to 1

[background.schemes]                 # optional: a picture per scheme file
sakura-night = "backgrounds/night.jpg"

[logo]
image = "logo/logo.svg"              # SVG, or PNG up to 1024 px
image-light = "logo/logo-dark-ink.svg"  # optional, for light schemes
show = ["jog", "deck-art"]           # empty jogs, empty cover boxes
```

Over the picture, panels and the deck header draw see-through, while the
mixer and FX slots sit on near-solid plates and pads and buttons stay
solid, so controls are easy to find; waveforms and overviews keep their
dark background. The library shows the picture only faintly. Without a
logo, empty jogs show openDJ's mark in dark grey. The top bar, the splash
screen and About always show openDJ's own logo, and `opendj skin validate`
refuses openDJ's logo files. It also warns when text over the dimmed
picture would be under 4.5:1: raise `dim` or use a calmer picture.

### Fonts

A skin can set the interface font and the font for readouts (BPM, times,
pitch). Put the font files in `fonts/` and name their families in
`skin.toml`:

```toml
[fonts]
ui = "Chivo"
numbers = "Chivo Mono"
```

```
Sunset/
  skin.toml
  fonts/Chivo-Regular.ttf
  fonts/Chivo-Bold.ttf
  fonts/ChivoMono-Regular.ttf
  fonts/OFL.txt
```

Only fonts you may share are used: the skin's `license` is `OFL-1.1` or
`Apache-2.0`, or the font's own licence text (such as `OFL.txt`) is in
`fonts/`. Bring each weight you want as its own `.ttf` or `.otf` file,
under 4 MB each. The numbers font gets digits of one width, so readouts
don't jitter: a font with tabular digits (most UI fonts have them) or a
monospaced one works. Leave `[fonts]` out and openDJ keeps its own fonts.

### Layouts

A skin can also bring layouts: files in `layouts/` that start from a
built-in layout and change only what they name. The layout menu (the
layout pill at the top left) keeps the built-in names: while the skin is
in use, picking 2-Deck opens the skin's 2-Deck layout, its name shown dim
beside it. A skin with two layouts on one base lists both under it. The
**Skin / Standard** switch at the foot of the menu goes back to openDJ's
own layouts and keeps the skin's colors, icons and faces.

```toml
#:schema https://opendj.app/schema/skin/1/layout.json
name = "Stage"
base = "2-deck"
bands = ["top-bar", "waveforms", "decks", "fx-bar", "mic", "tools", "library"]

[band.waveforms]
height = "xl"

[band.fx-bar]
show = false

[deck]
header = ["master"]
transport = "rings"

[[option]]
id = "mic"
label = "Mic strip"
kind = "switch"
default = true
controls = "band.mic.show"
```

- `base` is the layout it starts from: `2-deck`, `player`, `4-deck` or
  `lite`. Anything the file leaves out stays as in that layout.
- `bands` lists the window's strips from top to bottom: `top-bar`,
  `waveforms`, `decks`, `fx-bar`, `tools` (the grid editor and Stems bar),
  `sampler`, `mic` and `library`. The library takes the room left.
  `sampler` and `mic` show only in a layout that lists them.
- `[band.<name>]` sets `show` (shown when the layout is picked; the top
  bar's buttons still switch it), `height` for the waveforms (`small`,
  `medium`, `large` or `xl`) and `slots` for the sampler (8 or 16).
- `[deck]` picks a built-in style for each deck part: `pads` (`tiles` or
  `bars`), `pad-times`, `transport` (`buttons` or `rings` beside the jog),
  `jog-bpm`, `tempo` (`edge`, `edge-range`, `beside-jog` or `hidden`) and
  `header`, the labelled buttons in each deck's header (`key-sync`,
  `beat-sync`, `master`). `edge-range` is `edge` with the fader's range
  (**±8%**) under it; click it to pick another.
- `[mixer] knobs` sets the mixer's knob rows from `trim`, `high`, `mid`,
  `low` and `filter`.
- Each `[[option]]` shows under **Settings › Appearance › Skins › Adjust
  skin** while the layout shows: a `switch` for a `show` or a deck
  switch, a `choice` (with `choices`) for a height, the sampler's slots or a
  deck style. `controls` names what it sets, like `band.mic.show` or
  `deck.pads`. openDJ keeps each DJ's choices with the layout.

A layout only arranges parts openDJ already has, and holds no code. A
misspelt or unknown name is a warning with its file and line, and the base
layout fills in. Starting with **Shift** (safe start) skips skin layouts.
The Circuit sample skin comes with two, Circuit Stage and Circuit Console:
copy them to see the files.

#### Deck canvas

In a 2-Deck layout, `[deck.canvas]` places each deck's own parts freely on
a picture of your own, like a hardware unit's faceplate. Draw the left
deck, with the mixer on its right; the right-hand deck shows it flipped.

```toml
[deck.canvas]
size = [800, 200]                # design units
background = "canvas/deck.svg"   # optional

[[deck.canvas.place]]
part = "jog"
at = [438, 4]                    # top-left corner
size = [180, 150]

[[deck.canvas.place]]
part = "play"
at = [532, 158]
size = [88, 36]
```

- `size` is the canvas in design units. openDJ scales it to each deck at
  the largest size that fits, keeping its shape, and centres it. A deck's
  body is about four times as wide as it is tall, so a shape near
  `[800, 200]` fills it without gaps at the sides.
- `background` is an SVG in the skin. Like frames, its colours can name
  tokens such as `var(--panel)` or `var(--accent)`, so it follows the
  scheme showing.
- Each `[[deck.canvas.place]]` puts one `part` at `at` with `size`, both in
  design units. The parts are `jog`, `play`, `cue`, `sync`, `tempo`,
  `pads`, `loop`, `bpm`, `key` and `time`; each works as it does on the
  usual deck and lays itself out in the box it gets.
- `mirror = false` keeps the right-hand deck the same way round.

The deck's header, with its title and overview, stays above the canvas. A
part you don't place is left off the deck (a controller still reaches it),
so place everything a DJ needs. A part placed twice, an unknown part or a
part reaching past the canvas is a warning; a part bigger than its box is
cut off at its edge. Keep Play, CUE and SYNC big enough to hit in a dark
booth. The right-hand deck flips the background too, so keep words and
logos out of it or set `mirror = false`. Under a canvas, the `[deck]`
styles `tempo` and `transport` do nothing. Only `base = "2-deck"` layouts
take a canvas; 4-Deck keeps its strips.

### Making a skin with an AI assistant

[opendj.app/skins/llms.md](https://opendj.app/skins/llms.md) tells an AI
assistant everything it needs to write a skin: the files, colors, icons,
faces, fonts and layouts, and the rules a skin follows. Give it that file (or its
address) with a description or a picture of the look you want, then put
the folder it writes in your Skins folder and check it with
`opendj skin validate`.

### Finding a color's name

**Inspect skin** closes Settings and shows, wherever you point, the color
there and the token names drawn in it, and over an icon the icon's name
(the `icons/<name>.svg` that replaces it). Click to copy them, then paste
them into your scheme. **Esc** ends it.

### Checking a skin

Settings lists a skin's problems under it, and so does the command line:

```
opendj skin validate Sunset
```

It takes a skin's name in the Skins folder, a folder or a `.opendjskin`
file, and prints one line per problem, `file:line: message`: an unknown or
misspelt name, a renamed token (with its new name), a value that can't be
read, text with contrast under 4.5:1 against what it sits on, a preview
over 2 MB, an icon with no built-in icon of its name or that openDJ
refuses, or a frame or button face without a usable `data-slice` or with
a colour name openDJ doesn't know. A last line lists what the skin brings
(icons, control faces, frames, button faces with their states, fonts,
layouts, pictures). These are warnings: the rest of the skin still applies. It exits
with 1 only when the skin can't load at all (no `id`, `name`, `license` or
`skin_api`, or files it can't read).

Editors that check TOML against a JSON Schema (Taplo, Even Better TOML in
VS Code) read the `#:schema` line at the top of each file and complete and
check names as you type.

### Sharing a skin

Zip the skin's folder, rename the zip to `.opendjskin`, and share it; a
`.opendjskin` file stays under 20 MB. Pick a licence that lets others use
it, such as CC0-1.0 or CC-BY-4.0, and make a look of your own rather than
a copy of another app's.

To list it in the gallery, sign in with GitHub and use **Share a skin** on
[opendj.app/skins](https://opendj.app/skins/). The upload is checked like
`opendj skin validate`: errors stop it, warnings show on its page.
The page also draws the skin's control faces, frames and button faces
(each button with its hover, on and pressed faces) in the scheme picked
under the preview, so people see its shapes before they get it. The
gallery takes open licences only (CC0, CC BY, CC BY-SA, GPL, MIT, OFL) and
original looks: a skin named after another DJ app isn't listed. The id in
`skin.toml` is yours once uploaded. To publish a new version, raise
`version` and upload again; openDJ then offers **Update** to everyone who
got it.
