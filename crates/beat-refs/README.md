# beat-refs

Builds beat-grid reference sets from your own music for `beat-bench`
(`beat-bench --dir OUT`). Nothing here is committed or uploaded: the output
folder holds links to your audio and a `.beats` file beside each, one beat a
line as `seconds [position]` (position 1 is a downbeat). The library is only
read.

## Raveform matches

[Raveform](https://mir-aidj.github.io/raveform/) has hand-marked beats,
downbeats and sections for 1,423 EDM tracks from DJ mixes, but not the
audio. `beat-refs raveform` finds those tracks in your library and moves
the beats onto your copy.

1. Download and unzip the dataset outside the repository, for example to
   `~/raveform` (it has `tracks.jsonl` and `structures/beats/`). Check its
   licence terms on the dataset page first.
2. Run:

   ```sh
   cargo run --release -p beat-refs -- raveform ~/raveform ~/beat-bench/raveform
   ```

   It matches by artist and title (label and "Original Mix" ignored) and
   length (within 8 s, `--slack`), then works out where the annotated
   beats fall in your file. `matches.tsv` lists every match and its checks.
3. Score: `cargo run --release -p beat-bench -- --dir ~/beat-bench/raveform`.

Your copy can start a little earlier or later than the YouTube upload the
annotators used. From the beats alone, the offset is found to the beat
(within about 30 ms) but not always to the right beat, so those files get
beats without bar positions and beat-bench scores only tempo and beats.
For bars too, put Raveform's own audio for the matched tracks in a folder,
named by YouTube id, and pass `--copies`:

```sh
cut -f1 ~/beat-bench/raveform/matches.tsv | tail -n +2 > ids.txt
yt-dlp -x --audio-format wav -o "$HOME/raveform-audio/%(id)s.%(ext)s" -a ids.txt
cargo run --release -p beat-refs -- raveform ~/raveform ~/beat-bench/raveform --copies ~/raveform-audio
```

Then the two waveforms are lined up to the millisecond. Use WAV: an `.m4a`
read directly puts every beat 21 ms late (the AAC encoder delay).

## Gold set: grids you checked by ear

The grids in your library are not a reference until someone has checked
them. Build a gold set of 30 to 50 tracks, starting with the hard ones.

1. Make a list called **Gold grids** and drag the tracks in.
2. For each track, load it, press the pencil (or G) and check the grid by
   ear with the metronome on, all the way through:
   - every beat line on the kick (or where the kick would be);
   - bar 1 on the real "one" (Set Downbeat, or shift it a beat);
   - a tempo change only where the music really changes tempo.
3. Fix what's wrong. An edited grid counts as checked. If the analysed grid
   was right as it was, lock it (padlock) so it counts too.
4. Export:

   ```sh
   cargo run --release -p beat-refs -- gold ~/beat-bench/gold
   cargo run --release -p beat-bench -- --dir ~/beat-bench/gold
   ```

   Tracks in the list that nobody checked yet are listed and left out. A
   grid imported from another app doesn't count until you edit or re-analyse
   and lock it.

Bars are counted four beats from the grid's bar 1, as the app does.
