---
title: Energy and set stage
---

Two columns help plan a set: **Energy**, how intense a track sounds from
1 to 10, and **Set Stage**, whether a track tends to sit in the
**Warm-up**, the **Build** or the **Peak** of a set. Both are worked out
by analysis. Your star rating and your own tags, such as a stage tag
group of your own, stay as they are: nothing here reads or changes them.

Show them from the list's header (right-click, under Music). The Info
panel shows both for the selected track. Search them with `energy:7`,
`energy:>=7` or `energy:3-5`, and `setstage:warmup`, `setstage:build` or
`setstage:peak` (`stage:peak` works too). They work in smart lists as
well.

## How energy is rated

openDJ measures energy the way [Euphoria](https://github.com/lvndry/euphoria),
an open key and energy analyser, publishes its energy model (version 4),
and gives the same ratings on the same files.

Every 4 seconds, 8 seconds of the track's mono mix are measured:

| Measure | More energy when | Scores 0 at | Scores 1 at | Weight |
| --- | --- | --- | --- | --- |
| Spectral flux: how much the sound changes from moment to moment | busier | 0.0045 | 0.0105 | 0.65 |
| Integrated loudness (EBU R128) | louder | -14 LUFS | -6.5 LUFS | 0.40 |
| Onsets: kicks, claps, hats and other sharp attacks | more per second | 2.5 /s | 7 /s | 0.10 |
| Loudness range (EBU R128) | narrower | 12 LU | 1.5 LU | 0.05 |

Each measure scores 0 to 1 between its two anchors. The scores are
averaged by weight, the average is stretched so 0.1 to 0.9 covers the
scale, and the scale is cut into ten steps. A track rates the mean of its
**body**: the stretches at most 6 LU quieter than its loudest tenth. A
long quiet intro, outro or breakdown doesn't pull the rating down.

Flux and onsets don't depend on how loud the file is; turning a track
down changes only its loudness.

### Energy scale

The anchors were set so that dance music spreads over the scale, so calm,
ambient or journey music lands mostly at 1 or 2. **Settings › Library ›
Analysis › Energy** turns the measuring on and picks how the column reads:

- **Off** (the default): nothing is measured and both columns stay empty.
- **Fixed**: the rating above. The same track rates the
  same in every library.
- **My library**: the same score ranked among your own tracks and cut into
  tenths, so a calm library spreads from 1 to 10 too. A track's number can
  move as you add tracks.

## How the set stage is worked out

A track's stage is its place among your library's tracks, as Euphoria's
set stage describes it: the share of your tracks it is faster than
(weight 0.7), louder than (0.2) and steadier in loudness than (0.1).
Below 0.145 it is **Warm-up**, from 0.46 **Peak**, between them **Build**.

The tempo is openDJ's own, including grids you edited or imported, so a
70 BPM track stays at 70 rather than being counted at 140. A track without
a tempo has no stage, and nothing has one until at least 10 tracks have a
tempo. A stage moves as your library changes.

Stages follow common DJ practice: sets usually rise in tempo and loudness.
In music where tempo and loudness don't say where a track goes, such as
ceremony or journey sets, your own tags say it better.

## Older tracks

When you turn Energy on, tracks already analysed get theirs in the
background, read again from their audio; the pass rests while a deck
plays. Until then their Energy is empty.

Estimated cost: measuring adds 1 to 2 minutes of analysis per 1,000
tracks, and the background pass takes about 4 to 5 minutes per 1,000
tracks already analysed. Times vary with the computer and the files.

## Limits

- It measures sound, not feeling: a quiet track with a tense vocal can
  lift a room.
- Mastering counts: a loud, compressed master rates higher than a dynamic
  one of the same music.
- Energy is the same model on every genre; its scale is set on dance
  music, and it follows listeners less closely on acoustic and ambient
  music.
