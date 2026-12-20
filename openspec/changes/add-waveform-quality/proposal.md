# Proposal

Planned for: **v0.9.8 · More test releases before 1.0** (a user request, issue #1462, 2026-12-08)

## Why

The large waveforms draw for every pixel on every frame, up to the display's refresh rate (165 Hz on some laptops). With a GPU that costs a few milliseconds. Without one, the whole window is drawn on the CPU: Windows' WARP, Mesa's llvmpipe, or Slint's CPU fallback since #1369. There the waveforms alone can take most of a frame, and the DJ sees stutter. Step 1 of #1462 made the shader about twice as fast. Step 2 set a target: a frame in 16.7 ms or less at the 95th percentile. Some computers will still miss it, and they need a lighter way to draw that switches on by itself.

## What Changes

- **Settings › Appearance › Waveforms gets a Quality row: Auto, High or Low.** Auto is the default.
- **High** draws everything, as now.
- **Low** draws less:
  - The summary only. There is no close-up wave from the samples when zoomed right in.
  - No white attacks on RGB, which saves the look back at what came before each column. The grey fade stays.
  - On HiDPI screens, the large waveforms draw at one pixel per point and the window scales them up.
  - At most 60 frames a second on faster displays.
- **Auto** starts at High and watches the first 10 seconds a deck plays. If the window took longer than 16.7 ms to draw for more than 5% of those frames, it switches to Low for the rest of the session. It also starts at Low on a computer with no GPU (a CPU adapter). It remembers Low for that graphics adapter, so the next launch starts at Low without stuttering first. Picking Auto again forgets that and tests again.
- The Quality row's info says what Auto chose on this computer. The frame log line says which quality drew.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `waveforms`: a quality setting, with Auto picking Low on slow graphics

## Out of Scope

- A per-deck quality.
- Turning off other effects of the UI (the jog marker, meters). The frame log already shows where that time goes.
- Raising quality again during a session. Auto only steps down; the DJ can pick High.

## Difficulty

**Small to medium: one PR.**
- A view quality in the waveform crate: a shader flag and a texture scale.
- The setting and the probe in the app.
- A redraw cap that respects the frame timer.

## Performance

Low cuts the waveforms' cost by about a quarter for the summary at most zooms, more when zoomed in close. On a 2x screen it draws a quarter of the pixels. Capping a 165 Hz display at 60 Hz cuts drawing by about 2.7x. The probe keeps one duration per frame for 10 seconds.
