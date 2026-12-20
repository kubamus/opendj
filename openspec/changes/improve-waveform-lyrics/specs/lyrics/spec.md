## ADDED Requirements

### Requirement: Readable lyrics on the waveforms
When a track with timed lyrics is on a deck and Vocals › Lyrics is on, its big waveform SHALL show a cyan bar along its bottom edge under every stretch someone sings, each line from its first word to its last, at every zoom. Over the bar, only the words from 2 seconds before the play line to 6 seconds after SHALL show, fading in and out at the ends. Each word SHALL be drawn at its own width, never cut, at the time it is sung unless the word before it needs the room, when it SHALL be drawn just after that word. The word being sung SHALL be lit and fill with cyan as it is sung, and words already sung SHALL be cyan. Only the words that show SHALL be handed to the window.

#### Scenario: Words near the play line
- **WHEN** deck A plays a track whose line "Hold the line" is sung from 0:39.4 to 0:43.4 and the deck is at 0:40.5
- **THEN** the words of that line show whole over a cyan bar at the foot of deck A's waveform, "Hold" cyan and "the" filling

#### Scenario: Zoomed out
- **WHEN** the waveforms show 40 seconds and the next verse starts 15 seconds after the play line
- **THEN** the bar shows where the verse starts and its words don't show yet

#### Scenario: Fast words
- **WHEN** four words are sung within half a second at a zoom where each needs a third of a second of width
- **THEN** each shows whole, one after the other, none on top of another

### Requirement: Line ticks on the overview
A deck's overview SHALL mark where each line of its timed lyrics starts with a small cyan tick while Vocals › Lyrics is on.

#### Scenario: Finding the chorus
- **WHEN** a track with timed lyrics is loaded
- **THEN** its overview shows a tick at each line, and the gaps between groups show the breaks

### Requirement: Lyrics timing nudge
The Lyrics tab SHALL offer a nudge for the track's timed lyrics in 50 ms steps, earlier or later, saved as the offset of the track's `.lrc` file, and the waveforms, the karaoke screen and Player SHALL follow it at once.

#### Scenario: Extended mix
- **WHEN** the lyrics of an album version are on an extended mix that starts 16 bars later and the DJ nudges them 32 s later
- **THEN** the words line up with the singing everywhere, and do so again the next time the track loads
