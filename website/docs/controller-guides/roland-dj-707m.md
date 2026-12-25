## Getting started

1. Connect the DJ-707M to the computer with a USB cable (the **PC A** or
   **PC B** port) and install Roland's driver if your system asks for one.
2. Set each channel's input switch to **PC**.
3. In **Settings › Audio**, choose the DJ-707M as the sound card.
4. openDJ picks this mapping by itself.

Use the **4-Deck** layout to see all four decks on screen.

This mapping is in Beta: it was written from Roland's MIDI implementation
chart for the DJ-707M, on top of Jan Holthuis' mapping for the DJ-505, and
nobody has tried it on a DJ-707M yet.

- **PLAY/PAUSE**, **CUE** and **SYNC** work as on screen. SHIFT + CUE goes
  back to the start of the track; SHIFT + SYNC switches sync off. Holding
  SYNC keeps the deck synced.
- **Platter**: with **VINYL** lit, touching the top scratches and the rim
  bends; with it off the whole platter bends. SHIFT + platter searches
  through the track. SHIFT + **VINYL** is slip.
- **KEY** is key lock and **RANGE** steps the tempo range (8%, 16%, 50%).
- **DECK** switches each side between its two decks; each deck sends on its
  own MIDI channel.
- **Pads**: HOT CUE (SHIFT + pad clears), AUTO LOOP (1/8 to 16 beats), LOOP
  ROLL, MANUAL LOOP (pads 1-4: in, out, exit/reloop, on/off; pads 5-8: half,
  double, move back, move on), SAMPLER, VELOCITY SAMPLER and PITCH PLAY.
  In hot cue mode **PARAMETER 2 −/+** nudge the beat grid.
- **Mixer**: TRIM, HI, MID, LOW, FILTER/FX, the channel faders, CUE and the
  crossfader. The level meters follow openDJ's decks. A channel switched
  away from **PC** carries the input plugged into the controller.
- **FX 1 and FX 2**: the three effect buttons switch the unit's effects, the
  three level knobs set them, BEATS sets the mix, and **CH 1-4** and **AUX**
  send a channel to the unit.
- **SELECT** moves through the track list (SHIFT: through the lists on the
  side). **LOAD** loads the track (SHIFT: unloads the deck), **BACK** steps
  back, **AREA** moves between the lists and the tracks, **OPEN / PREP**
  opens what is selected and **A. PREP** adds the track to Automix.
- **SAMPLER** sets the level of the samplers.

Not mapped: the microphone, BOOTH, ZONE, MASTER, MIXING and SPLIT controls
(they act inside the DJ-707M's own mixer), the Cue Loop, Saved Flip, Saved
Loop, Slicer and Slicer Loop pad modes, VIEW, the channels' CROSS FADER
switches and the CROSS FADER CURVE knob.

## When you try it

- Check that the buttons and pads light up a moment after openDJ starts. The
  mapping switches the DJ-707M to its computer-controlled mode the way the
  DJ-505 needs; if the lights stay off or flicker, tell us.
- Load a track on each of the four decks and check PLAY, CUE, SYNC, the
  pads and the platter follow the deck you picked with **DECK**.
- Turn **SELECT** both ways: it should move one track for each click.
- Move every mixer knob and fader on all four channels.
- Press each pad mode button, with and without SHIFT, and check the pads
  change colour and do what the list above says.
- Play a track and watch the channel level meters.
- Tell us what the channels' CROSS FADER switches and the CROSS FADER CURVE
  knob should do, so we can map them: **Help › Show Logs and Crash Reports**
  with `OPENDJ_MIDI_DEBUG=1` set shows what they send.
