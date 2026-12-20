## ADDED Requirements

### Requirement: Skins
openDJ SHALL load skins from its data folder's `Skins/` folder, as folders or `.opendjskin` zips, each with a `skin.toml` manifest naming an id, name, version, licence, skin API version, base (Dark or Light) and one or more scheme files. A scheme SHALL start from Dark or Light, MAY set about 15 base colours from which the other Theme colours are derived, and MAY override any Theme colour or control style value by name; values it leaves out SHALL keep the base value and unknown names SHALL be reported without failing. Settings SHALL offer each skin and scheme found next to Dark, Light and Match system, SHALL save the choice, and SHALL offer a copy of the current look as a new skin with every value in it. A changed skin SHALL take effect when the window regains focus, without a restart. Text whose contrast against its background falls under 4.5:1 SHALL be named in Settings and by `opendj skin validate`. Settings SHALL keep a preferred skin for Dark, Light and both high-contrast appearances, and Match system SHALL switch among them with the OS. A personal tweaks file SHALL apply over any skin, for all skins or one, with brightness, contrast and tint controls, and SHALL survive skin updates. An inspect mode SHALL show the token names under the pointer. Token names SHALL stay stable within a skin API version, with renamed tokens kept as aliases. Holding Shift at launch SHALL open with the built-in Dark. A skin SHALL reach every native window. Skins SHALL NOT run code. The large waveforms SHALL keep their own colour setting.

#### Scenario: A DJ's skin
- **WHEN** the DJ saves `Skins/Sunset/skin.toml` with `base = "dark"` and a scheme with a new accent and panel colour, then picks Sunset in Settings › Layouts
- **THEN** the accent changes on every pill, power button, knob arc and menu at once, the panels change, everything else stays Dark, and openDJ opens in Sunset next time

#### Scenario: Editing while open
- **WHEN** the DJ edits the active scheme in a text editor and switches back to openDJ
- **THEN** the new colours show without a restart

#### Scenario: Checking a skin
- **WHEN** the DJ runs `opendj skin validate Sunset` on a skin with a misspelt token and text under 4.5:1
- **THEN** it prints each problem with its file and line, exits 0 because both are warnings, and Settings shows the same warnings while the skin still applies

#### Scenario: Missing skin
- **WHEN** the saved skin has been removed from `Skins/`
- **THEN** openDJ opens in the skin's base, Dark or Light

#### Scenario: A short scheme
- **WHEN** a scheme sets only its base colours (background, panel, text, accent and the deck colours)
- **THEN** every list, pill, menu, border and text shade follows from them, with no token left at the base skin's colour

#### Scenario: Tweaks survive an update
- **WHEN** the DJ lowers Brightness and changes the panel colour in My tweaks for the Sunset skin, then installs a new version of Sunset
- **THEN** the new version applies with the same tweaks, and Reset on the panel colour returns it to Sunset's

#### Scenario: Match system
- **WHEN** the DJ picks Sunset for Dark and Daylight for Light with Match system on, and the OS switches to light
- **THEN** openDJ switches to Daylight

#### Scenario: Finding a token
- **WHEN** a skin author turns on Inspect skin and hovers the deck's BPM pill
- **THEN** a card shows the tokens that colour it with their values, and a click copies them

#### Scenario: Safe start
- **WHEN** a skin makes the text unreadable and the DJ holds Shift while openDJ starts
- **THEN** openDJ opens in the built-in Dark, and the skin is chosen again at the next normal start
