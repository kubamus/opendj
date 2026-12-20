## ADDED Requirements

### Requirement: Skin assets
A skin SHALL be able to replace any of openDJ's named icons with an SVG file of the same name, give knobs, faders, the crossfader and the jog a face picture, and bring open-licence fonts for the interface and for numbers. Everything a skin leaves out SHALL stay built in. Replaced icons SHALL take their colour from the theme, as the built-in ones do (a skin draws them in white). SVG files SHALL be refused if they hold scripts, animation or links outside the file, and assets over the size limits or unreadable SHALL fall back to the built-in ones with a warning. `opendj skin validate` SHALL report unknown icon names and asset problems with their file. Skins SHALL NOT run code.

#### Scenario: A skin's own icons
- **WHEN** a skin holds `icons/play.svg` and `icons/cue.svg` and the DJ picks it
- **THEN** every play and cue button shows the skin's icons in the theme's colours, and every other icon stays built in

#### Scenario: An unsafe SVG
- **WHEN** a skin's `icons/sync.svg` contains a `<script>` element
- **THEN** openDJ keeps the built-in sync icon and Settings and `opendj skin validate` name the file and line

#### Scenario: A number font
- **WHEN** a skin brings an OFL font and sets it as its numbers font
- **THEN** BPM, time and pitch readouts use it with digits of one width, and the rest of the interface keeps its font
