## ADDED Requirements

### Requirement: Waveform quality
Settings › Appearance › Waveforms SHALL offer a Quality of Auto, High or Low, Auto at first, saved. High SHALL draw the waveforms in full. Low SHALL draw the summary only (no close-up wave from the samples), SHALL leave out RGB's white attacks, SHALL draw the large waveforms at one pixel per point on HiDPI screens, and SHALL redraw moving waveforms at most 60 times a second. Auto SHALL start at High, except at Low on a graphics adapter that is a CPU or that Auto chose Low on before. Auto SHALL switch to Low for the session when, over the first 10 seconds a deck plays, more than 5% of the window's frames take longer than 16.7 ms to draw, and SHALL remember Low for that adapter. Picking Auto again SHALL forget it and test again. The row's info SHALL say what Auto chose.

#### Scenario: Slow computer
- **WHEN** Quality is Auto and the window takes 30 ms to draw a frame while the first deck plays
- **THEN** after 10 seconds the waveforms switch to Low, and openDJ starts at Low on that computer next time

#### Scenario: No GPU
- **WHEN** openDJ draws with a CPU adapter and Quality is Auto
- **THEN** the waveforms draw at Low from the first frame

#### Scenario: Fast computer
- **WHEN** Quality is Auto and frames take 5 ms
- **THEN** the waveforms stay at High

#### Scenario: Picked High
- **WHEN** the DJ picks High on a slow computer
- **THEN** the waveforms draw in full and Auto's test doesn't run
