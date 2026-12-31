# Proposal

Planned for: **v0.9.9**

## Why

An FX cell has room for one control and D/W, but effects have more than
that. Each built-in effect has up to four settings and the echoes three
switches (`MANIFESTS` in `crates/engine/src/effects.rs`); the cell shows
one setting, so Echo's Feedback and Ping Pong, Reverb's Damping or
Phaser's Stages cannot be reached on screen at all. The echoes' switches
were squeezed in as the letters LC · HC · FZ, in the 2-Deck cells only,
where they also push the beat length into its own arrow. A plugin effect
shows nothing but EDIT, which opens its own window, and its presets cannot
be picked. No effect can be saved with its settings and called up again,
which users have asked for (a user request, 2026-12-30; whole-unit presets
are issue #1671).

## What Changes

- **Effect panel.** Every effect cell keeps one main control and D/W. A
  sliders icon, centred between the main control and D/W and shown only
  while the pointer is over the cell, opens a small panel under the cell
  with every setting of that effect as a named knob with its value, its
  switches by full name (Low Cut, Hi Cut, Freeze) and Reset. A right-click
  on the effect's name opens the same panel (with Remove effect in it); on
  a touch screen a long press does. The same panel in the 2-Deck cells,
  the 4-Deck rows and the Beat FX.
- **LC · HC · FZ leave the cell.** While a switch is on, the icon stays
  shown and lit, so a frozen echo is never unexplained.
- **On deck.** The panel picks which setting the cell shows as its main
  control (Echo's Feedback in place of its length, say), per effect.
- **Effect presets.** A preset is one effect with its settings under a
  name. The panel has a preset pill (‹ name ›, a list, Save). The effect
  list shows an effect's presets as a second level, so "Echo · Dub Tape"
  loads in one click, and the cell shows the preset's name after the
  effect's. Presets are small files in the openDJ folder that can be
  shared; openDJ ships a few for the main effects.
- **Plugin effects.** The panel shows a plugin's parameters eight to a
  page, named by the plugin, with pages for the rest and Choose knobs to
  put eight favourites first. Its preset pill lists the plugin's own
  presets and the DJ's, as the instrument preset picker does. EDIT still
  opens the plugin's window.
- **Slots remembered.** Each slot's effect, settings, switches and preset
  come back on the next start (today only Trails and favourites do).

## Capabilities

### Modified Capabilities

- `effects`: effect panel, effect presets, plugin effect parameters and
  presets, slots remembered between sessions

## Out of Scope

- Whole-unit presets (three slots at once with one knob driving several
  settings): issue #1671, which can build on these files.
- New effects or new settings for existing ones.
- Presets on the phone remote and tablet FX pages (they keep showing the
  loaded effect; a preset loaded on the desktop is heard there too).
- Stepping presets from a controller: the controls are added (step 2.5),
  bundled mappings are not changed here.

## Impact

crates/app/ui (fxbar.slint, a new fx_panel.slint, icons), crates/app
(effect preset store, slot state in settings, plugin FX parameter lists),
crates/app-core (preset file format, so the tablet can read it later),
crates/engine (effects.rs: preset and main-control controls per slot;
plugins.rs: more than four parameters of a plugin effect, its presets),
crates/plugin-host (presets for effect plugins), guide/fx.md,
supported-controls.txt.
