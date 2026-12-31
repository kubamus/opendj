# Tasks

## 1. Effect panel

- [ ] 1.0 Engine: `linked_parameters` (which settings D/W drives, Beat FX aware) and `load_count` (raised after a newly loaded effect's settings reset) per slot, with engine tests
- [ ] 1.1 `Icons.sliders`; the icon in `FxControls` centred between the main control and D/W, shown on cell hover, while the panel is open and while a switch is on; `FxSwitches` removed
- [ ] 1.2 `fx_panel.slint`: knobs with names and values for every setting, switch chips, Reset, Remove effect; opened by the icon, a right-click on the name and a long press
- [ ] 1.3 The same panel in the 4-Deck rows and the Beat FX
- [ ] 1.4 On deck: the cell's main control per effect (`fx_main_control`)
- [ ] 1.5 Guide (guide/fx.md), translations
- [ ] 1.6 Check on a Mac: icon on hover, panel placement at the window edges, no click turning the new knobs

## 2. Effect presets

- [ ] 2.1 Preset file format and reader in `app-core`, with tests (every bundled preset matches `MANIFESTS`; unknown format or effect skipped); bundled presets for Echo, Reverb, Tape Echo, Flanger, Phaser and Filter
- [ ] 2.2 Preset pill and SAVE in the panel; rename and delete for the DJ's own
- [ ] 2.3 Presets as a second level in the effect list; preset name on the cell
- [ ] 2.4 `next_effect_preset` / `prev_effect_preset` / `loaded_effect_preset` per slot in the engine's registry; supported-controls.txt
- [ ] 2.5 Check by ear and with the FX quality bench: no click loading a preset on a sounding effect

## 3. Slots remembered

- [ ] 3.1 `fx_slots`: built-in slots restored through `load_count`; plugin slots by key only; a missing plugin leaves the slot empty

## 4. Plugin effects

- [ ] 4.1 Plugin host: every parameter of a plugin effect listed and set from the app on every copy through the host-thread setter; a copy started later takes a sibling's state
- [ ] 4.2 The panel for plugins: eight knobs to a page, page names, Choose knobs (`fx_plugin_knobs`)
- [ ] 4.3 Plugin presets in the panel's preset pill: the plugin's own and saved states
- [ ] 4.4 Check on a Mac with a VST3, a CLAP and an AU effect

## Workflow follow-up

- Archive the change once its last PR is merged, so the main specs take its requirements.
