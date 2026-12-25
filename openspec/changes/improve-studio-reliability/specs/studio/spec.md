## ADDED Requirements

### Requirement: Crash recovery
openDJ Studio SHALL keep a recovery copy of every open set that has unsaved changes, written in the background without touching the audio thread, and SHALL remove it when the set is saved or closed without saving. On start, Studio SHALL offer to recover or discard each copy left by a Studio that is no longer running, and SHALL NOT offer a copy that a running Studio still holds.

#### Scenario: Recovering after a crash
- **WHEN** Studio is killed 10 seconds after the user moved a clip in a saved set, and is started again
- **THEN** Studio offers to recover that set, and Recover opens it with the clip in its new place and marked as unsaved

#### Scenario: Discarding
- **WHEN** the user picks Discard for an offered set
- **THEN** the set opens as it was last saved, and the copy is kept aside for 7 days before it is deleted

#### Scenario: A clean exit
- **WHEN** the user saves the set and quits
- **THEN** the next start offers nothing

### Requirement: Delay compensation
openDJ Studio SHALL delay each track by the difference between the largest device latency of any track or return and its own, so that tracks with devices that look ahead, oversample or report latency stay in time with the others. Sends, the cue bus, sidechain inputs, rack chains and mixer automation SHALL follow the same alignment. A track monitoring a live input SHALL NOT get the added delay. Exported and frozen audio SHALL start at the same place as without latent devices.

#### Scenario: A limiter with lookahead
- **WHEN** two tracks play the same clip and one has a Limiter with 3 ms lookahead that never reduces gain
- **THEN** inverting one track leaves silence at the main output

#### Scenario: Playing live
- **WHEN** a track with Monitor In plays a keyboard while another track holds a plug-in reporting 20 ms
- **THEN** the keyboard is heard without the extra 20 ms

### Requirement: Recording latency
openDJ Studio SHALL place recorded audio earlier by the input and output latency the audio driver reports, and recorded notes earlier by the output latency, plus an offset the user can set per device. Settings › Audio SHALL show the reported input and output latency. Studio SHALL offer a loopback measurement that sets the offset.

#### Scenario: Recording to the metronome
- **WHEN** the metronome's output is cabled to an input and recorded for four bars
- **THEN** each recorded click lies within 1 ms of its beat

#### Scenario: A driver that reports wrongly
- **WHEN** the user runs Measure with a loopback cable on a device whose report is 4 ms short
- **THEN** Offset is set to 4 ms and later takes land on the beat
