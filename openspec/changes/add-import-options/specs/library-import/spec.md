## ADDED Requirements

### Requirement: One page per app
Settings › Library › Import SHALL list every app openDJ can import from, set-up ones first, each with its state (Sync, Once, Found, Not found). Choosing one SHALL show its options below: its library, a preset, the parts it has, Keep in sync or Import once, who wins per part, and Import, Stop and Remove. The same page SHALL set up an import and change it later.

#### Scenario: Set up from the page
- **WHEN** a DJ chooses rekordbox, picks Prep only and presses Import
- **THEN** rekordbox's cues, loops, grids and phrases come onto tracks already in the library, and no tracks or lists are added

### Requirement: Parts
Each importer SHALL say which parts its app keeps: new tracks, hot cues, memory cues, saved loops, beat grids, phrases, colours, ratings and plays. Only those SHALL be offered. A part switched off SHALL leave what already came in from that app as it is.

#### Scenario: Grids off
- **WHEN** beat grids are switched off for an import that brought grids in before
- **THEN** the next sync neither changes nor removes those grids

#### Scenario: New tracks off
- **WHEN** new tracks are switched off
- **THEN** only tracks the library already has (by file, or the same song) get the app's parts

### Requirement: Presets
The page SHALL offer Everything, Tracks and lists, and Prep only, which set the parts and list groups, and SHALL show Custom when the ticks match none of them.

#### Scenario: Custom
- **WHEN** a DJ on Everything switches off memory cues
- **THEN** the preset shows Custom

### Requirement: Import once
Keep in sync SHALL read the app's library again at start when it has changed. Import once SHALL read it when set up, when its options change and when the DJ presses Import again, and not when the app's library changes.

#### Scenario: Once
- **WHEN** an import set to Import once and the app's library changes
- **THEN** the next start brings nothing new in

### Requirement: Who wins per part
Tags SHALL follow the app or openDJ, as before. Cues SHALL Merge (as before), follow the app (its cues replace those of the parts it brings, the DJ's own too) or follow openDJ (only onto tracks with no cues from elsewhere). Grids SHALL follow the app unless edited here (as before) or follow openDJ (only onto tracks with no grid, or the app's own earlier grid).

#### Scenario: openDJ's cues
- **WHEN** cues follow openDJ and a track already has hot cues set in openDJ
- **THEN** the app's cues don't come onto it
