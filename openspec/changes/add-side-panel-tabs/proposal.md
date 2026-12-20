# Proposal

Planned for: **v0.9.8 · More test releases before 1.0** (a user request after a design review with mockups, issue #1497, 2026-12-08)

## Why

The browser's right side panel has outgrown its tabs:

- Shortlist and Playlist are two tabs for one idea, a list to build while browsing.
- Info repeats its own name under its tab, and stacks a second row of tabs (Track, Tags, File) inside it.
- Related only shows something for tracks linked as versions or played next to each other.
- New tabs would no longer fit in the default 340 px.

DJs also asked for a text pad for the gig, a place for requests (weddings, karaoke), a tab just for tagging, and the side panels other DJ apps have: tracks that mix with the deck (a match panel), what was played tonight (a history panel), requests and a karaoke singer list.

## What Changes

- **Queue** is the Automix tab's new name; Automix stays its power button. The track menu's Add to Automix becomes Add to Queue.
- **Lists** merges Shortlist and Playlist: one tab with a picker whose first entry is the unsaved list, now called **Picks**, then the DJ's playlists. Dropping on the Lists title adds to whichever is open.
- **Info** loses its repeated title; Track and File are two small switches instead of a second tab row.
- **Tags** is its own tab: Info's tag fields alone.
- **Match** replaces Related: for the track playing now (or the one selected, by a switch) its linked versions, what was played next to it, and the 30 library tracks that mix best with it, by key steps and tempo change.
- **Tonight**: the tracks played in this History session, newest first, with the time each was played.
- **Notes**: one plain text pad, saved as it is typed.
- **Requests**: one list for the gig: guest requests, must-plays, do-not-plays and karaoke singers, each matched to the library; drag or load a found one, find or put on Wanted a missing one; played ones are struck through; a deck loading a do-not-play track says so.
- On a fresh install Queue, Lists, Info and Tags show; Match, Tonight, Notes, Requests and Lyrics are in the tab chooser (right-click the tab titles), each with a one-line description. Saved tab choices keep their places under the new names.

## Capabilities

### New Capabilities

- `side-panel`: the side panel's tabs and what each holds.

## Out of Scope

- Guests sending requests from a phone (a page like the phone remote, by QR code); more than one request list (one per gig); tips.
- A Sampler tab (the sampler stays on the deck pads).
- An icon rail or two stacked panes (other directions from the review, not picked).

## Impact

`library_side.slint`, new `library_side_tabs.slint`, `info.slint`, `library_state.slint`; `browser/side_tabs.rs`, `sidelist.rs`, `side.rs`, new `side_match.rs`, `side_notes.rs`, `requests.rs`; `played.rs` (do-not-play note); docs guide pages.
