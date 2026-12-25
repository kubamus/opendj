# Proposal

Planned for: **v0.9.9**

## Why

The FX units only work on a whole deck. A user request asks to put an
effect on one stem: echo the vocal, reverb the drums, while the rest of
the deck plays on dry. Today only the stem pads' small stem effect (Echo,
Reverb, Roll, Trans) reaches single stems.

## What Changes

- Each effect slot gets a `stem` (`[EffectRack1_EffectUnitN_EffectM],stem`:
  0 whole deck, 1 Drums, 2 Bass, 3 Melody, 4 Vocal). On a stem the effect
  works on that stem of each deck it is sent to; the rest of the deck
  passes by dry. Drums take the hi-hats split from them.
- The engine plays a picked stem in a lane of its own beside the rest of
  the deck (its own time-stretcher while key-locked, the deck's EQ, filter
  and sculpt again), and adds it back, so the deck sounds the same until
  the effect changes it.
- The effect's band menu gets a Stem section (Vocal, Melody, Bass, Drums in
  their stem colours). A stem replaces the bands; the band bars show the
  stem's short name (VOC, MEL, BAS, DRM) in its colour.
- The FX unit header lines (4-Deck layouts) show the stem tag after the
  deck chips.
- On a track without stems the slot works on the whole deck.

## Capabilities

### Modified Capabilities

- `effects`: effects on one stem

## Out of Scope

- A band within a stem (bands and stems don't combine).
- More than one stem per slot.

## Impact

crates/engine (effects.rs `STEM_LANES`, slot lanes; engine.rs and
engine/deck.rs `StemLane`), fxbar.slint `BandBars`, guide/fx.md,
supported-controls.txt.
