## ADDED Requirements

### Requirement: Energy and Set Stage columns
The track list SHALL offer Energy and Set Stage columns, both sortable, and the Info panel SHALL show both. Energy SHALL show on the scale picked in Settings › Analysis › Energy: Off (the default: both columns empty), Fixed (the rating analysis found) or My library (the track's score ranked among the library's tracks with energy, cut into ten equal steps). Set Stage SHALL be Warm-up, Build or Peak from the track's percentiles among the library's tracks with a tempo: tempo (weight 0.7), integrated loudness (0.2) and narrowness of loudness range (0.1), counting ties by half; below 0.145 Warm-up, 0.46 and above Peak, else Build. The tempo SHALL be the track's own in openDJ. A track without a tempo, or in a library with fewer than 10 tracks with one, SHALL have no stage; a track without a loudness range SHALL be scored from tempo and loudness with their weights scaled to fill the score. Neither column SHALL read or change the star rating or the DJ's tag groups.

#### Scenario: Slow tracks are not peak tracks
- **WHEN** a 70 BPM ambient track sits in a library of tracks from 60 to 130 BPM
- **THEN** its stage comes from 70 BPM, not 140, and it is Warm-up or Build

#### Scenario: A calm library on its own scale
- **WHEN** Energy scale is My library in a library where most tracks rate 1 on the fixed scale
- **THEN** the Energy column spreads them over 1 to 10, keeping their order

#### Scenario: The DJ's own fields stay
- **WHEN** energy and stage are shown for a track with 3 stars and a "Trip Stage" tag
- **THEN** its stars and its tag are unchanged
