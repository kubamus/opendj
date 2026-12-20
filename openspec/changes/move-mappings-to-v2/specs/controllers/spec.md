## ADDED Requirements

### Requirement: Converting Mixxx mappings to version 2
`opendj mapping convert` SHALL write a Mixxx mapping as a version 2 mapping in which a script binding whose handler only sets one app control is a plain binding to that control, and SHALL keep a script binding wherever the converted mapping would act differently from the original on any message. It SHALL use the bundled device file made from the same Mixxx file for control names, and SHALL convert a folder of mappings in one run with a report.

#### Scenario: A handler that only sets play
- **WHEN** a Mixxx mapping's PLAY note calls a function that sets `play` on press
- **THEN** the converted row binds `[Channel1],play` and the mapping acts as before

#### Scenario: A handler that looks at the deck
- **WHEN** a handler reads another control (whether a loop is on) before setting one
- **THEN** the row stays a script binding

### Requirement: Rows with no condition all act
When a control is used, every row for it and its `when` whose condition holds SHALL be a candidate; the one with the most condition terms SHALL act, and on a tie between rows with conditions the last listed SHALL act. Rows with no condition SHALL all act when no row with a condition holds.

#### Scenario: Two bindings on one message
- **WHEN** a mapping has two rows with no `if` on SMART CFX + SHIFT, one per deck
- **THEN** both act
