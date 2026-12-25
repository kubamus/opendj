# Proposal

Planned for: **v0.9.9**

## Why

Deck FX units sit before the channel fader, so cutting a deck with its
fader or the crossfader also cuts the echo or reverb tail. Club mixers let
those tails ring out (post-fader effects), and a user request (issue
#1723) asks for the same.

## What Changes

- Each FX unit gets a `trails` switch (`[EffectRack1_EffectUnitN],trails`).
  With it on, the unit runs on its decks after their channel fader and the
  crossfader: a cut stops what goes into its effects, and their tails ring
  on in the main mix.
- A Trails button (fading bars) in each FX unit's header line (the 4-Deck
  layouts' FX bar), right of D/W.
- Trails is saved per unit (`fx_trails` setting) and restored on start.
- With an external mixer (no faders here) the units stay on the deck
  outputs, Trails or not.

The headphone-only FX mode stays in `add-fx-pre-post-and-headphone`; this
change takes its pre/post-fader part.

## Capabilities

### Modified Capabilities

- `effects`: post-fader FX units (Trails)

## Out of Scope

- Hearing a Trails unit in the deck's headphone cue: the cue stays
  pre-fader, so it plays the deck without that unit's effects.
- Headphone-only FX (`add-fx-pre-post-and-headphone`).

## Impact

crates/engine (effects.rs `Stage`, engine.rs post-fader pass), FX bar UI
(fx_trails.slint), settings, guide/fx.md, supported-controls.txt.
