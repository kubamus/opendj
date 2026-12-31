# Design

Mockups: the panel, the plugin panel, presets in the effect list and the
icon were picked from mockups on 2026-12-30 (option 1 with a sliders icon
on hover).

## The cell

- Row 2 stays: band bars, the main control (beat length or a slider),
  then D/W. `FxSwitches` goes. A 16 px sliders icon (new `Icons.sliders`)
  sits centred in the free space between the main control and D/W.
- The icon is shown while the cell is hovered, the panel is open, or any
  switch of the effect is on (then lit in the unit's tint). It has a
  `TipWatch` tip "Effect settings". Hover is the cell's, not the icon's,
  so the icon does not flicker while the pointer crosses the cell.
- One-line rows (4-Deck `with-name`) and the Beat FX use the same icon in
  the same place; where a row is too narrow for it, right-click on the
  name is the way in.
- The name pill shows "Echo · Dub Tape" (preset part in the tint, elided
  first) while the settings are a saved preset's; it goes back to "Echo"
  once a setting is moved away from the preset.

## The panel

- One `PopupWindow` component (`fx_panel.slint`), 330 px wide, under the
  cell, kept inside the window. It closes on a click outside or Esc. Only
  one is open at a time.
- Header: effect name, "Deck 1 · FX 2" (or "Beat FX"), preset pill, SAVE.
- Knobs: one `ArcKnob` per `parameterK` with the name from
  `parameter_names` and a value text. A setting D/W drives (`link`, and
  `link_beat_fx` on the Beat FX, in effects.rs) is not a knob of its own:
  the panel shows it as "D/W" with the setting's name under it, the same
  control as on the cell. The engine says which settings are linked for
  the slot (`linked_parameters`, a bit mask indicator per slot, Beat FX
  aware), so the panel never guesses.
- A beat-synced effect's length is shown as the same `BeatChooser`, not a
  knob.
- Switches: chips with full names, from `num_button_parameters`.
- Footer: On deck (a menu of the effect's settings), Reset (the effect's
  defaults, switches off, preset cleared), Remove effect.
- Knobs are the shared controls, so Map mode marks (`MapMark`) work on
  them and a controller can be mapped to `parameterK` from the panel.

## On deck

Per effect kind (not per slot), saved in settings as
`fx_main_control: { "Echo": 2 }`. Default is today's (`beats` when the
effect has a length, else `EffectList.slider-params`). Settings D/W
drives are not offered. The cell draws a
`ParamSlider` for a chosen setting. The engine is unchanged: the cell only
picks which `parameterK` it draws.

## Presets

- A preset: the effect's stable id (the `Kind` name, not the display name,
  so a renamed effect keeps its presets), the parameters D/W does not
  drive (0..1), switches, `band`, and `beats` for an effect with a length
  (then its time parameter is left out: `beats` sets it). Not D/W,
  enabled, stem or routing: those are how it is being played, not the
  sound. A linked setting keeps following D/W, so loading a preset never
  changes how much of the effect is in the mix.
- Comparison ("is the slot on preset X") ignores the linked settings and,
  for an effect with a length, compares `beats` only.
- File: one JSON file per preset in `<config>/FX presets/<effect id>/<name>.json`
  with a `"format": 1` field; a file with a newer format or an unknown
  effect is listed nowhere and left untouched; bundled ones are compiled in and read-only
  (Save on one makes a copy). Names are unique per effect. The reader lives
  in `app-core` (pure, tested; it gains serde/serde_json, already in the
  workspace) so the tablet can use it later. A test checks every bundled
  preset against `MANIFESTS`.
- The engine stays preset-free: the app sets the slot's controls,
  parameters first, then `beats`. The effects already smooth their
  parameters.
- Loading an effect resets its settings on the audio thread when it first
  sees the new kind, so settings written right after `loaded_effect` would
  be lost. Each slot gets a `load_count` indicator the engine raises once
  the reset is done; the app writes a preset's (or a remembered slot's)
  settings only after it has seen the count move. Tested in `engine`
  without audio.
- "Is the slot on preset X" is worked out by comparing the slot's values
  with the preset's (to 1/1000), not stored, so moving a knob away and back
  shows the name again and nothing can go stale.
- Per-slot controls registered in `SlotControls` beside `next_effect`, so
  mappings, OSC and MCP see them: `next_effect_preset`, `prev_effect_preset`
  (push) and `loaded_effect_preset` (index, -1 for none), named after the
  unit-level `next_chain_preset` / `prev_chain_preset` /
  `loaded_chain_preset` stubs that issue #1671 will fill. The app acts on
  them.

## Plugin effects

- Today a plugin effect gets its first four parameters on
  `parameter1..4` (`plugins.rs`, `MAX_PARAMETERS`). The helper already
  reports every parameter (`info.params`) and page names for instruments.
- The engine's slot controls stay at four (controllers and the tablet rely
  on them). The panel talks to the plugin host directly for the rest:
  `PluginHost::effect_parameters(unit, slot)` (index, name, value text)
  and `set_effect_parameter(unit, slot, index, value)`. Once attached, the
  audio thread owns a copy's connection, so the setter goes through the
  host-thread path the plugin client already has for parameters by index
  (`plugin-host` client), to every copy of the plugin (one per routed
  deck). `ParamFollow` keeps owning the first four (`parameter1..4`); the
  panel's knobs for those four are the slot's controls.
- A copy started later (a deck routed to the unit while the plugin is
  loaded) takes its state from a sounding sibling copy, not from the kept
  file, so all copies sound the same.
- Choose knobs stores eight parameter ids per plugin key
  (`fx_plugin_knobs`), as instrument macros do; page 1 is those, later
  pages the plugin's own order.
- Presets: the plugin's own (VST3/AU preset files, CLAP preset discovery,
  the existing `presets.rs` listing by plugin key) and the DJ's saved
  states. Loading sets the state on every copy. This is the existing
  instrument path (`SoundRequest::Preset`) opened to effect slots.

## Slots remembered

`fx_slots` in settings: per unit and slot the effect (by stable id or
plugin key, not by number, so a changed plugin list does not load the
wrong one) and, for built-in effects, what a preset holds. For a plugin
slot only the key: its sound comes back from the kept state
(`kept_sound`, per plugin key), which already wins over the slot's knobs
when a plugin starts. Saved a moment after the last change; restored
through the same `load_count` hand-over as a preset, since the first
audio block would otherwise reset the settings. The "Deck FX defaults"
requirement becomes the first-run state.

## With add-beat-fx-targets

Both changes edit `fxbar.slint` and the `effects` spec, in different
places: that one the Beat FX header, line and section (target chips,
hiding the section) and the unit headers; this one `FxControls`' second
row and a new panel file. They touch no requirement in common and
neither needs the other first; the second to land merges main.

- Where Beat FX is hidden (no controller with a Beat FX section), its
  panel is simply not reachable; nothing here shows the section.
- The panel's header says "Beat FX" for that unit, not "Deck 1 · FX 1",
  as that change titles its plugin windows.
- `fx_slots` holds what a slot is loaded with; where a unit is sent stays
  in that change's own settings. Neither stores the other's part, and a
  preset never changes a send.
- A Beat FX plugin can have up to five copies there (four decks and the
  main mix); "every copy" above covers them.

## Steps

PRs that each stand alone: the engine's `linked_parameters` and
`load_count` with tests (0), the panel for built-in effects (1), presets
(2), remembered slots (3), then plugins (4).

## Risks

- A panel over the browser while playing: it is small, opens under its
  cell and closes on any outside click; it never takes keyboard focus from
  the library search.
- Hover-only icon is invisible on touch screens: long press on the name
  and right-click cover it; the guide says so.
- Setting four parameters and switches at once on a sounding echo could
  click: checked by ear and with the FX quality bench in step 2.
