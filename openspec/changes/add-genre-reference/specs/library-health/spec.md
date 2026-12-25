## ADDED Requirements

### Requirement: Genre reference
openDJ SHALL ship a table of known genres, each with a parent genre and the other ways it is written, and SHALL use it without a network connection.

#### Scenario: Offline
- **WHEN** the computer has no network
- **THEN** the Tags page still tells known genres from unknown ones

### Requirement: Genre twins by meaning
The Tags page SHALL count two genres as spelled alike when the table gives them the same genre, as well as when they differ only by case, spaces or punctuation. Each such genre SHALL show the spelling Roll up would give it, and Roll up SHALL keep the most used spelling. A name that is a genre of its own SHALL never count as another genre's spelling.

#### Scenario: Abbreviation
- **WHEN** 40 tracks have "Drum & Bass", 6 have "Drum and Bass" and 2 have "DnB"
- **THEN** Roll up offers the three as one and gives all 48 tracks "Drum & Bass"

#### Scenario: A genre of its own
- **WHEN** the library has "Garage" and "UK Garage"
- **THEN** they are not offered as one

### Requirement: Unknown genres
The Tags page SHALL list genres the table doesn't know on a Not known tab, with the nearest known genre beside each when one is close, and SHALL give the listed or ticked genres their suggestion only when the DJ asks. A placeholder such as "Other" SHALL get no suggestion.

#### Scenario: Typo
- **WHEN** a track's genre is "Deep Huose"
- **THEN** Not known lists it with "Deep House", and Fix changes the track's genre to the spelling of "Deep House" the library already uses

#### Scenario: A genre of the DJ's own
- **WHEN** the DJ uses "Sunrise Set" as a genre
- **THEN** it is listed as not known with no suggestion and Fix leaves it alone

### Requirement: Combined genres
The Tags page SHALL list genres that hold several known genres on a Combined tab. Split SHALL show each track's change for review before anything is written, keep the first as the genre and add the others to the track's tags in the tag group the DJ picked, keeping the tags already there, or drop them when no group is picked. Groups that hold one tag per track SHALL NOT be offered. A genre the table knows whole SHALL NOT be listed.

#### Scenario: Two genres in one field
- **WHEN** a track's genre is "House / Techno" and the DJ splits it with the group Style picked
- **THEN** its genre is "House" and it has the tag "Techno" in Style

#### Scenario: A separator in a name
- **WHEN** tracks have the genres "Drum & Bass" and "R&B/Soul"
- **THEN** "Drum & Bass" is not listed, and "R&B/Soul" is listed as R&B with Soul

#### Scenario: An unknown part
- **WHEN** a track's genre is "House / Sunrise Set"
- **THEN** it is listed, and Split keeps "House" and adds "Sunrise Set" as written
