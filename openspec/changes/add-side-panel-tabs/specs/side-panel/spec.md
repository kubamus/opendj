## ADDED Requirements

### Requirement: Side panel tabs
The side panel SHALL offer the tabs Queue, Lists, Info, Tags, Match, Tonight, Notes, Requests and Lyrics. On a fresh install Queue, Lists, Info and Tags SHALL show and the others SHALL be off. Right-clicking the tab titles SHALL open a chooser with a switch, a grip and a one-line description for each tab. Tabs saved under their old names (Automix, Shortlist, Related) SHALL keep their places and switches under the new names; a saved Playlist tab SHALL be dropped, as Lists holds it.

#### Scenario: Fresh install
- **WHEN** openDJ starts with no saved tab choice
- **THEN** the tab titles read Queue, Lists, Info, Tags

#### Scenario: Old names
- **WHEN** the saved tabs are Related (on), Automix (on), Shortlist (off)
- **THEN** the chooser lists Match (on), Queue (on), Lists (off), then the new tabs

### Requirement: Lists tab
The Lists tab SHALL show either Picks, a scratch list kept across restarts, or one of the DJ's playlists, picked from a menu whose first entry is Picks. Changes made while a playlist shows SHALL go into that playlist. Tracks dropped on the Lists title SHALL go to the end of the list open. Save SHALL make Picks a playlist named Picks.

#### Scenario: Picking a playlist
- **WHEN** the DJ picks a playlist in the Lists menu and drags a track onto the Lists title
- **THEN** the track is added to the end of that playlist

### Requirement: Match tab
The Match tab SHALL be about the track playing now, or the selected track when nothing is loaded or its switch says Selected. It SHALL list the track's linked versions, the tracks played next to it in the history, and up to 30 library tracks that mix best with it (fewest key steps, then the smallest tempo change, then the same artist last), leaving out tracks on a deck and tracks played this session. A track dropped on the tab SHALL be linked to the track the tab is about.

#### Scenario: Following the deck
- **WHEN** a track in 8A at 120 BPM plays and Match is open
- **THEN** "Mixes well" starts with tracks in 8A, 7A, 9A or 8B near 120 BPM

### Requirement: Tonight tab
The Tonight tab SHALL list the tracks played in this History session, last played first, each with the time it was played.

#### Scenario: A play
- **WHEN** a track has been heard in the master long enough to count as played
- **THEN** it shows at the top of Tonight with the time

### Requirement: Notes tab
The Notes tab SHALL hold one plain text pad, saved to `notes.txt` in the settings folder within a second of typing, and shown again on the next start.

#### Scenario: Kept
- **WHEN** the DJ types in Notes and restarts openDJ
- **THEN** the text is there

### Requirement: Requests tab
The Requests tab SHALL hold one list of requests, newest first. A request SHALL have what was asked ("Artist - Title" either way round, or a title), a kind (Guest, Must, Sing or Never) and a note. Each request SHALL be matched to the library track that answers it best; a found one SHALL be draggable to a deck and load on double-click; a missing one SHALL offer Find in Library and Add to Wanted. A request SHALL show as played once its track is played this session or it is marked played. A deck loading a track on a Never request SHALL say "On Do not play".

#### Scenario: Request found
- **WHEN** the DJ adds "Beyoncé - Love On Top" and the library holds it
- **THEN** the line shows "in library" and double-clicking it loads the track on a free deck

#### Scenario: Do not play
- **WHEN** a Never request answers a track and the DJ loads that track
- **THEN** the deck shows "On Do not play" for a few seconds
