# Proposal

Planned for: **v0.9.8 · More test releases before 1.0** (a user request after a design review with mockups, issue #1503, 2026-12-08)

## Why

The lyrics lane on the large waveforms (add-waveform-lyrics) is hard to read in a mix:

- Each word is a chip as wide as it is sung, so short words are cut off. At the default zoom a quick word gets under 30 pixels, and zoomed out most words are cut.
- The lane is a dark 16 px band over the bottom of the waveform. It hides the bottom beat ticks, the base of a Half waveform and the vocals lane of the Stems look.
- Vocals › Lyrics replaces Vocals › Bar, so the DJ sees what is sung or where the vocals come, never both. Where the vocals come is what matters when planning a mix.
- Every word of the track is an item in the window whose position changes each frame, whether it shows or not.

## What Changes

- **A cyan bar under every stretch someone sings**, from the timed lyrics: each line from its first word to its last, with lines less than a second apart joined. It shows at any zoom, like Vocals › Bar, and needs no analysis.
- **Words only near the play line**, from 2 seconds before it to 6 after, fading in and out at the ends, sitting just above the bar.
- **Each word at its own width**, on a small dark backing, 11 px. A word that would overlap the one before is moved along just after it, so no word is cut. A new line keeps a wider gap. Zoomed in, every word sits at its own time.
- The colours stay: words sung cyan, the word being sung white and filling with cyan, words to come grey.
- **Only the words near the play line are handed to the lane** (about twenty), laid out again only when the zoom or tempo changes.
- Then: a tick on the overview where each line starts, so the DJ can find the chorus, and a timing nudge in the Lyrics tab (± 50 ms steps) saved as the `.lrc` file's offset, for lyrics timed to another version of the song.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `lyrics`: lyrics on the waveforms as a sung bar plus readable words near the play line; overview line ticks; timing nudge

## Out of Scope

- The vocal bar from the vocal analysis (Vocals › Bar) together with words: it runs a network over each track. The lyrics' own times give the bar for free.
- Censored words marks.
- Transcribing only the sung parts of the vocal stem.

## Difficulty

**Small to medium: two PRs.**
- The lane: the bar, the packing, the window of words.
- The overview ticks and the timing nudge.
