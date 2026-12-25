## ADDED Requirements

### Requirement: Plug-in check
`opendj plugins check` SHALL run every scanned plug-in through loading, playing, saving and reloading its state, each step in a separate helper process with a time limit, and SHALL write a table of the results as Markdown and JSON. A plug-in that crashes, hangs or waits for a window SHALL end only its own row. The check SHALL NOT open plug-in windows and SHALL NOT change the user's settings, plug-in list or sets.

#### Scenario: A plug-in that hangs
- **WHEN** one of 40 plug-ins never returns from loading
- **THEN** its row says "timed out" after the time limit and the other 39 rows are filled in

#### Scenario: Settings that don't come back
- **WHEN** a plug-in plays differently after its saved state is loaded into a fresh helper, as one with free-running modulation does
- **THEN** its save and reload step passes with the note "sounds different"

#### Scenario: A saved sound that goes silent
- **WHEN** a plug-in that made sound is silent after its saved state is loaded into a fresh helper
- **THEN** its save and reload step is marked failed
