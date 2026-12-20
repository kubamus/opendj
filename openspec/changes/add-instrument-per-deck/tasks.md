# Tasks

## 1. Engine cost

- [x] 1.1 Plugin blocks handed to every helper first and collected after: deck FX plugins across decks side by side, the instrument plays while the decks are worked out (`Connection::send`/`collect`, `EffectRack::process_blocks`)
- [x] 1.2 An instrument silent for a second, holding and getting no notes and on no deck sleeps until a note, a knob or a deck wakes it
- [x] 1.3 Preset sounds, plugin presets and knob picks go to the plugin host without the UI waiting for it, so one plugin starting never freezes the app (`PluginHost::tell`)

## 2. One instrument per deck

- [x] 2.1 Engine: `[Instrument1]` to `[Instrument4]` (inputs 2, 11, 12, 13; a deck plays one as `live_input` 1 + its input), each with its own notes, scale, chord, arpeggiator, sequencer, pads, knobs, view and hardware synth; `PluginMsg::Instrument` names its instrument
- [x] 2.2 Plugin host: a helper per instrument, each with its own crash/hang/CPU policy, started on a thread of its own so a slow plugin holds up no other; sound kept per plugin
- [x] 2.3 MIDI from per instrument, so one controller's tracks play different decks (`routing::set_instrument_source(n, ..)`); keyboards play the instrument on the deck they follow or are pinned to (read from `live_input`), a note off goes where its note on went, and mappings' `[Instrument1]` moves to that instrument
- [x] 2.4 App: the deck showing an instrument, the 4-Deck strip, presets, knob pages, art, macro lanes, note roll and the Jam tree follow each deck's instrument; a plug-in dropped on a deck takes the first free slot, and asks which to swap when all four are busy (the deck menu itself is `add-live-bar` 2.1)
- [ ] 2.5 Measure four heavy instruments on a Mac and record the audio health meter
- [ ] 2.6 Each instrument slot is a Session track (kind instrument): listed in the Session view, saved with the Session, one fader shared with the deck (`add-live-bar` 2.3, 2.4)
