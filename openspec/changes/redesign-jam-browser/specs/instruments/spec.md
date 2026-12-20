## ADDED Requirements

### Requirement: Jam browser column
The Jam source SHALL list instruments and presets in one narrow column with, from the top, Favorites | Recent | All, a search field, Instruments and Presets buttons, filter menus and a list. Presets SHALL list every preset of every instrument; Instruments SHALL list one row per instrument. The column SHALL open on Instruments when the app starts. Recent SHALL show only what went onto a deck lately, newest first.

#### Scenario: Recent
- **WHEN** Recent is on and Jun-6 V, then Vital, went onto a deck
- **THEN** the list shows Vital, then Jun-6 V

#### Scenario: Finding a warm pad
- **WHEN** Presets is shown, Pad is picked under Sound type and Warm under Character
- **THEN** the list shows only presets tagged Pad and Warm, from every instrument, with the count above it

### Requirement: Filter menus
The filter menus SHALL be, in order, Sound type, Genre, Style, Character, Instrument and Maker, each a small button on one or two wrapping lines above the list; clicking one SHALL open its chips under the buttons, one menu at a time. A button SHALL show its one pick ("Maker: Arturia") or how many are picked ("Genre (3)"). Each menu SHALL offer only values that still match the other picks and the search. Sound type, Genre, Style and Character SHALL use Arturia's lists, so its presets and openDJ's share one set of tags; picking a sound type SHALL show its sub-types as an indented row of chips inside the Sound type menu.

#### Scenario: Sub-types under a picked type
- **WHEN** Keys is picked under Sound type
- **THEN** Keys' sub-types (Bells, Mallets, ...) that some preset has show as chips under the types, and picking Bells narrows the list to Keys presets of that sub-type

#### Scenario: Closed menu with picks
- **WHEN** House and Ambient are picked under Genre and the menu is closed
- **THEN** its button reads "Genre (2)"

#### Scenario: Closed menu with no picks
- **WHEN** nothing is picked under Style and the menu is closed
- **THEN** its button shows only its name

### Requirement: Loading from the column
Clicking a row SHALL select it; double-clicking SHALL load it on a free deck; dragging it onto a deck SHALL load it there. Selecting a preset, by click or arrow key, SHALL load it straight away on a deck already playing its instrument, so presets can be heard one after another; a preset of another instrument SHALL need a double-click or a drag.

#### Scenario: Arrowing through presets
- **WHEN** deck A plays Vital and the Down arrow selects another Vital preset
- **THEN** deck A plays that preset at once

#### Scenario: Double-click
- **WHEN** a preset row is double-clicked and deck B is free
- **THEN** deck B plays that preset

### Requirement: Presets plugins ship for keyboards
Presets plugin makers ship in the keyboard preset standard (`.nksf` files) SHALL be listed under the plugin they are for, with their types, sub-types and characters mapped onto the Jam menus' lists, read from the files themselves and found through the newest keyboard browser database and the user's own folder. Only presets the plugin is known to load SHALL be listed, and Arturia's SHALL come from Arturia's own library only, so nothing lists twice. The interface SHALL not name the standard's owner or its products.

#### Scenario: An electric piano's presets
- **WHEN** an electric piano plugin whose presets ship as `.nksf` files is ticked
- **THEN** its presets list under it with Sound type Electric Piano, and selecting one plays it

### Requirement: One row per plugin
A plugin ticked in more than one format SHALL show as one row, in the format picked on its row, else the preferred format from Settings › Plugins › Instruments (VST3 unless set), and its own presets SHALL list once, from that format. The selected row SHALL offer its formats to pick from.

#### Scenario: Plugin in two formats
- **WHEN** Pigments is ticked as VST3 and AU and VST3 is preferred
- **THEN** the Instruments list shows one Pigments row, and selecting it shows VST3 and AU to pick
