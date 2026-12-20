# Proposal

Planned for: **v0.9.8 · More test releases before 1.0** (a user request after a design talk on decks and the Jam, issue #1419, 2026-12-06)

## Why

Sound can reach the master with nothing on screen showing it:

- Switching from 4-Deck to 2-Deck, Prep or Player only changes the layout: decks 3 and 4 keep playing, unseen.
- A Groove Box or instrument on deck 3 or 4 plays in 2-Deck but is never drawn.
- The Session has its own channel and keeps playing after leaving the Jam source; nothing outside the Jam source shows it.
- The instrument is an input like Mic and Aux, so it can sound on no deck at all.

And instruments live in two places: on decks, and as Session tracks, so an instrument on a deck is not part of the Session.

## What Changes

- **Live Bar**, a row over the library browser while it has something to show: a chip for everything that sounds but is not on screen in the current layout (a hidden deck, the Session, an instrument on no deck), with its number and colour, what plays, a level meter, mute, stop, and a click that brings it on screen. Empty, it takes no room.
- **A layout switch never stops sound.** What the new layout hides moves to the Live Bar.
- **The Session owns every live sound.** Instruments, the mic and aux inputs are Session tracks. A deck plays a **Track**, one **Session track**, or the **Session mix**, picked from the deck's menu or by dragging. A Session track on a deck leaves the Session main and goes through that deck's channel, with one fader shared by the deck and the Session. A plug-in dropped on a deck becomes a Session track shown on that deck. No deck is reserved.
- **Wording** across the app and docs: Track (a song), Session track, Deck, Channel, Session, Jam (the place), Instrument, Input, Device (a chain item), Controller (hardware), Layout, Role. "Instrument deck" goes; Settings › Devices becomes Audio & MIDI.

## Capabilities

### New Capabilities

- `live-bar`: the Live Bar and the layout-switch rule.

### Modified Capabilities

- Session view (`add-session-view` 1.4, 1.6 and 2.4 are done here: the Session bar becomes a Live Bar chip).

## Out of Scope

- Second screens (iPad roles, a second window): a later change, after the Live Bar and Session tracks on decks.
- More than four instrument slots; `add-instrument-per-deck` gives four.

## Impact

App window (`main.slint`, new `live_bar.slint`), deck menu, Session engine routing (`opendj-studio-engine`), `add-instrument-per-deck` app step, docs glossary.
