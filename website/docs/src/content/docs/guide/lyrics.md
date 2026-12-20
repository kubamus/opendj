---
title: Lyrics
---

openDJ shows the lyrics of the track playing in the **Lyrics** tab of the
side panel (next to Info). When the lyrics are timed, the line being sung
is lit and kept in view, and clicking a line plays the deck from there.

![The Lyrics tab following deck A](../images/lyrics-tab.png)

## Where lyrics come from

openDJ reads lyrics you already have. It looks for them in this order:

1. **An `.lrc` file beside the track**, with the same name: `Song.lrc` (or
   `Song.mp3.lrc`) next to `Song.mp3`. Tools such as LRCGET write these.
   Plain LRC gives a time for each line; enhanced LRC, with a time before
   each word (`<00:10.40>the`), gives a time for each word.
2. **The track's tags**: timed lyrics in an MP3's `SYLT` frame, and lyrics
   in `USLT` (MP3), `LYRICS` (FLAC and Ogg) and `©lyr` (M4A). Lyrics in
   these that are written as LRC are read as timed.

openDJ never sends lyrics anywhere. It fetches them only when you press
Find or analyze tracks; see [Find lyrics online](#find-lyrics-online).

## What the tab follows

The menu beside **Lyrics** picks the track:

- **Playing track** (the default): the deck playing, staying with it while
  it plays. When nothing plays, the deck played last, or the first deck
  with a track.
- **Selected track**: the track selected in the browser. Its line is lit
  when it is also on a deck.
- **Deck A** or **Deck B**.

Under the track's name the tab says how the lyrics are timed (by word, by
line, or not timed) and where they came from.

## In Player mode

The microphone button on the Player bar opens karaoke in the main window:
the album art with the title, artist, album and year on the left, and the
lyrics on the right as on the [karaoke screen](#karaoke-screen): a column
of the song that glides to the line being sung, its words filling with the
Sung words color, with count-in dots before a line after a break. The side
panel hides while it shows. Lyrics that aren't timed show as a list.
**Karaoke Screen** at the top right sends the lyrics to a window of their
own. Press the microphone again, or the ⌄ at the top left, to go back to
the library.

![Lyrics in Player mode](../images/player-lyrics.png)

## On the waveforms

When a track on a deck has timed lyrics, a cyan bar runs along the bottom
of its big waveform under every stretch someone sings, so you can see where
the vocals come at any zoom while you plan a mix. Near the play line, from
2 seconds before it to 6 after, the words show over the bar, each whole.
Words sung quickly are moved along a little so none overlap; zoom in and
each sits at the moment it is sung. The word being sung is lit and fills
with cyan, and words already sung stay cyan. Lyrics timed only by line
have their words spread over the line by length; [Time words](#time-words)
places them exactly. They show while **Vocals** is set to **Lyrics** (the
default) in the drop-down on the waveforms button in the top bar; **Bar**
shows the vocals found by analysing the track instead.

![Lyrics on a deck's waveform](../images/waveform-lyrics.png)

## Time words

Lyrics timed only by line (most of what LRCLIB has) light a whole line at
once. **Time Words**, under the track's name in the Lyrics tab, gives each
word its own time, so words fill as they are sung on the karaoke screen,
in Player mode and on the waveforms.

openDJ listens to the track's vocals with Whisper, on your computer:
nothing is sent anywhere. It separates the vocals first if the track has
no stems yet, then lines up the lyrics you have with the words it hears.
Words it can't make out are placed between those it can. The lyrics are
saved as an `.lrc` beside the track, timed by word.

The first time, openDJ downloads the Whisper model (about 550 MB). A track
takes a minute or so on a recent Mac. If Whisper can't make out enough of
the words, say for a track sung in a heavy mix or lyrics for another
version, the lyrics are left as they were and the tab says so.

### Transcribe

A track with no lyrics at all shows **Transcribe** in the Lyrics tab.
openDJ listens the same way and writes down the words it hears, timed by
word and split into lines at the pauses. They are saved as an `.lrc`
beside the track, and the tab says **Transcribed by openDJ**, since words
heard by ear can be wrong. Find or your own `.lrc` can replace them at
any time.

## Karaoke screen

**View › Karaoke Screen** (**⇧⌘K**, Ctrl+Shift+K on Linux and Windows)
opens the lyrics in a window of their own from any layout, as do
**Karaoke** in the Lyrics tab and **Karaoke Screen** at the top right of
Player mode's karaoke. It is for a TV,
a projector or a second display. When another display is connected, the
window opens full screen there. Double-click it, or press F, to switch full
screen on or off; Esc leaves full screen. Close it the same ways, or with
its window's close button.

Move the mouse over the karaoke screen and two buttons show at the top
right: **Cover** and **Full screen**. They fade out again after a few
seconds, so the room doesn't see them. The keys do the same: **C** for
Cover and **F** for full screen.

**Cover** puts the cover, with the title and artist under it, on the left
and the lyrics on the right. The lyrics glide from line to line and fade
out at the top and bottom of the screen. The background takes one color
from the cover. Press it again for the lyrics on their own.

openDJ remembers what you chose. The web page starts with the same choice,
and has the same buttons for whoever is watching it, which change only that
page.

**Settings → Appearance → Karaoke** has three more choices for the screen
and its web page:

- **Sung words**: the color the words fill with: Lilac, Ocean, Mint,
  Amber, Rose or White.
- **Lines**: **Few** shows the line to sing big in the middle, with the
  lines either side of it. **Many** shows a column of the whole song that
  scrolls as it is sung. Beside the cover the lyrics are always a column.
- **Light up**: **Word by word** fills the line as each word is sung.
  **Whole line** lights the line all at once when it starts.

![The karaoke screen](../images/karaoke-screen.png)

With the cover off, the line to sing is big in the middle, with the line before it faded above
and the next two lines below. The word being sung fills with lilac as it is
sung. Lyrics timed only by line have their words spread over the line by
length, so the fill is close but not exact; lyrics timed by word fill word
for word. After a break in the singing, the next line shows early, with
dots above it counting in the last four beats at the deck's tempo.

Like Player mode's lyrics, the screen follows the track playing, so it
moves over with Automix. While it is open, the Lyrics tab follows the
track playing too.

### On a TV or another device

The karaoke screen can also be a web page, for a smart TV's browser, a
tablet, or a laptop plugged into a projector. With the karaoke screen open,
press **Share** beside **Web page** in the Lyrics tab. The tab shows the
page's address, such as `http://192.168.1.20:7487/karaoke`: open it in a
browser on any device on the same network. The page shows the same lines,
word fill and count-in as the window, and keeps time itself between
updates. **Stop** takes it off the network; closing the karaoke screen
stops it too. openDJ remembers whether you shared it.

![The karaoke web page address in the Lyrics tab](../images/karaoke-page.png)

### Turning the voice down

While the karaoke screen is open, the Lyrics tab has a **Vocals** slider:
the level of the vocal stem on the deck the screen follows, from none on
the left to full on the right. Leave a little in as a guide for singers, or
take it all out. The level you set is kept for the next track the screen
follows, so a whole night can run with the voice down. Stems are separated
when a track loads, and the slider works once they are ready.

## Find lyrics online

openDJ can look a track up on [LRCLIB](https://lrclib.net), a free
community database of synced lyrics. Press **Find…** in the Lyrics tab. openDJ asks LRCLIB for the track by
its artist, title, album and length, and lists what it has, best first:
synced lyrics of the same length at the top. **Other length** marks lyrics
for another version of the track (a radio edit, say), whose timing won't
fit. **Use** saves the lyrics as an `.lrc` file beside the track, where
other apps find them too. If the track's folder can't be written, openDJ
keeps them in its own settings folder instead.

![Find lyrics](../images/find-lyrics.png)

### When tracks are analyzed

**Analyze Track** and **Analyze All** also look up each track that has no
lyrics yet and save the closest match LRCLIB has, the first in the list
Find would show. Lyrics of another length are saved as plain words only,
since their timing wouldn't fit, and a track LRCLIB marks instrumental is
left without. Tracks are looked up one at a time, a little apart, and
openDJ waits whenever LRCLIB asks it to. To pick other lyrics, press
**Find…** in the Lyrics tab and choose **Use** on the ones you want.

Only the track's names and length are sent to LRCLIB, and only when you
press Find or analyze tracks. To keep Analyze from looking lyrics up, turn
off **Find lyrics when analyzing**; to stop openDJ asking LRCLIB at all,
turn off **Find lyrics online**. Both are in Settings › Library › Health.
