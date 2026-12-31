## ADDED Requirements

### Requirement: Effect panel
Every effect slot SHALL show one main control and D/W, and SHALL offer a
panel with every setting of the loaded effect as a named control with its
value, its switches by name, and a reset to the effect's defaults. The
panel SHALL open from a sliders icon between the main control and D/W that
is shown while the pointer is over the slot, and from a right-click or
long press on the effect's name. The icon SHALL stay shown and lit while a
switch of the effect is on. The panel SHALL be the same in every layout's
deck FX and in the Beat FX.

#### Scenario: Reaching a hidden setting
- **WHEN** the DJ opens the panel of a slot with Echo loaded
- **THEN** Time, Feedback and Ping Pong are shown with their values, Send as the D/W control, and Low Cut, Hi Cut and Freeze as switches

#### Scenario: A switch left on
- **WHEN** Freeze is on and the panel is closed
- **THEN** the slot's sliders icon is shown lit without the pointer over the slot

#### Scenario: Choosing the main control
- **WHEN** the DJ sets On deck to Feedback for Echo
- **THEN** every slot with Echo shows Feedback as its main control, also after a restart

### Requirement: Effect presets
The DJ SHALL be able to save a loaded effect's settings (its parameters
other than the one D/W drives, its switches, length and band) under a name and load them again in any slot,
from the panel and from the effect list. A preset SHALL NOT change the
slot's D/W, on/off state or routing. A slot whose settings equal a
preset's SHALL show the preset's name after the effect's. Presets SHALL be
files in the openDJ folder that can be copied to another computer, and
openDJ SHALL ship read-only presets for its main effects.

#### Scenario: Loading from the effect list
- **WHEN** the DJ picks Echo › Dub Tape in a slot that holds Reverb
- **THEN** the slot loads Echo with the preset's settings, keeps its D/W and on/off state, and shows "Echo · Dub Tape"

#### Scenario: Moving away from a preset
- **WHEN** the DJ turns Feedback after loading Dub Tape
- **THEN** the slot shows "Echo" alone

### Requirement: Plugin effect settings
The panel of a plugin effect SHALL show the plugin's parameters eight to a
page under the plugin's own names, let the DJ choose the eight on the
first page, and list the plugin's own presets and the DJ's saved ones. A
change SHALL reach the plugin on every deck the unit is sent to.

#### Scenario: A plugin with many parameters
- **WHEN** the DJ opens the panel of a plugin effect with 30 parameters
- **THEN** eight are shown with a page control for the rest, and turning one changes the sound on every deck the unit is sent to

### Requirement: Slots remembered
Each slot's effect, settings, switches and length SHALL be restored when
openDJ starts again; the deck FX defaults apply only until a slot has been
changed. A plugin effect SHALL be found again by its identity,
and a slot whose plugin is gone SHALL start empty.

#### Scenario: Restart
- **WHEN** the DJ quits with Tape Echo at a changed Wow in deck 1's second slot and starts openDJ again
- **THEN** that slot holds Tape Echo with the same Wow

## MODIFIED Requirements

### Requirement: Deck FX defaults
Each deck's own unit (units 1 to 4) SHALL start with Reverb, Echo and Gate in its three slots the first time openDJ runs, and after that with what each slot last held.

#### Scenario: Fresh start
- **WHEN** openDJ starts for the first time
- **THEN** each deck's FX show Reverb, Echo and Gate, all off

#### Scenario: Later start
- **WHEN** the DJ replaced Gate with Flanger in deck 1's unit and starts openDJ again
- **THEN** that slot shows Flanger, off
