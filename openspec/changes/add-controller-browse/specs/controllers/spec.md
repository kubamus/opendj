## ADDED Requirements

### Requirement: Controller categories
Every controller SHALL have one of these categories: Keys, Pads, Assignable, Surfaces, Decks, Mixers, Standalone, Sequencers, Grooveboxes, Synths, Pedals or Wind. The category SHALL come from the mapping's `category` attribute; without one openDJ SHALL guess it (a mapping with deck controls is Decks, a keyboard mapping or a device whose notes play instruments is Keys, a device with a synth profile is Synths, anything else is Assignable). The DJ SHALL be able to change a mapping's category in the Controller Editor (Kind), for every device using that mapping, and the choice SHALL be kept. Settings › Controllers SHALL group devices by category, in a card for each. The category SHALL set defaults only and SHALL NOT limit what a mapping can do.

#### Scenario: Guessed and changed
- **WHEN** a Launchpad X with no category in its mapping is plugged in
- **THEN** it shows in the Assignable card, and after the DJ picks Pads in the Controller Editor's Kind menu it shows in the Pads card and browses from the Focus target, also after a restart

### Requirement: Browse actions with a target per controller
Controllers SHALL browse through a `[Browse]` group of actions: `move` (signed steps from a knob), `step` (signed steps from next/previous buttons), `enter`, `back`, `column` (signed), `load`, `load_deck` and `target`. Each controller SHALL have its own browse target, Library, Instrument or Focus, starting from its category (Decks, Mixers and Standalone: Library; Keys, Synths and Wind: Instrument; the others: Focus), and `target` SHALL change only that controller's target. With the Library target the actions SHALL move the library browser (and the Jam column) by the keyboard browsing rules. With the Instrument target they SHALL move the instrument deck's preset list: `move` SHALL walk through presets in the current group showing the name without loading it, `enter` and `load` SHALL load the preset under the cursor, `step` SHALL load the next or previous preset at once, and `back` and `column` SHALL move between the groups and the presets. With the Focus target they SHALL act on the browser pane or preset picker the DJ last clicked or typed in. `column` and `back` SHALL never load a track or a preset. The item under each controller's cursor and its target SHALL be published as controller texts. The `[Library]` browsing controls SHALL act as `[Browse]` with the Library target and the `[Instrument1]` preset controls as `[Browse],step` and `load` with the Instrument target, so existing mappings keep working.

#### Scenario: Two controllers browse different things
- **WHEN** a DDJ-FLX4 (target Library) and a Komplete Kontrol M32 (target Instrument) are connected, and the DJ turns both browse controls
- **THEN** the FLX4 moves through the tracks and the M32 steps the instrument deck's presets, and neither moves the other's cursor

#### Scenario: Column never loads
- **WHEN** the track list has the keys and a pad mapped to `[Browse],column` +1 is pressed while a deck plays
- **THEN** the cursor moves to the next pane and no deck loads a track

#### Scenario: Stepping presets without hearing each one
- **WHEN** the Instrument target is on and the DJ turns the browse knob three steps, then presses it
- **THEN** the screen and the preset picker show each preset name in turn, and only the third preset loads, on the press

#### Scenario: Preset buttons load at once
- **WHEN** the Instrument target is on and the DJ presses a next-preset button twice
- **THEN** the second preset after the current one is loaded and heard, with no press needed

#### Scenario: Old mappings
- **WHEN** a mapping sends `[Library],MoveVertical` and `[Instrument1],preset_next`
- **THEN** they move the library and step presets as before, whatever the controller's browse target
