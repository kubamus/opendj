---
title: Skin tokens
---

<!-- Written by scripts/skin_tokens.py from crates/skin/tokens.toml: do not edit. -->

Every colour a skin can set, by the name a scheme uses in `[colors]`,
with its built-in Dark and Light value. A value is a colour
(`#rrggbb` or `#rrggbbaa`), another token's name, `alpha(token, f)`,
`mix(a, b, f)` or `tint(#rrggbb)` (a lilac shade moved onto the accent,
as the built-in look writes its accent shades). Tokens marked with a base colour are set by that entry in
`[base-colors]`; most others follow the base colour nearest to them.
Names stay the same within a skin API version.

This page and the JSON Schemas for
[skin.toml](https://opendj.app/schema/skin/1/skin.json) and
[scheme files](https://opendj.app/schema/skin/1/scheme.json) are CC0. An editor
that checks TOML against a schema (Taplo, Even Better TOML) reads a first
line like `#:schema https://opendj.app/schema/skin/1/scheme.json`.

## Style values

| Name | Built-in |
| --- | --- |
| `radius` | 6 |
| `pad-radius` | 3 |
| `small-radius` | 4 |
| `roundness` | 1 |
| `arc-width` | 1 |
| `ring-width` | 1 |
| `glow-blur` | 4 |
| `font-small` | 10 |
| `font-normal` | 13 |
| `font-large` | 17 |
| `font-xl` | 24 |

## Colours

| Token | Base colour | Dark | Light |
| --- | --- | --- | --- |
| `background` | `background` | `#0e0e10` | `#e4e3ea` |
| `panel` | `panel` | `#1a1a1c` | `#f7f6fa` |
| `card` |  | `#232326` | `#ffffff` |
| `panel-raised` | `raised` | `#232326` | `#ffffff` |
| `pill` |  | `#111113` | `#ffffff` |
| `pill-hover` |  | `tint(#17151e)` | `#ffffff` |
| `segment-on` |  | `#26262b` | `#e6e5ec` |
| `segment-track` |  | `#141416` | `#e9e8ee` |
| `segment-pick` |  | `#3a3a40` | `#ffffff` |
| `pill-list` |  | `#262629` | `#ffffff` |
| `thumb` |  | `tint(#ece8ff)` | `lilac-text` |
| `thumb-hover` |  | `#ffffff` | `tint(#7d5fe0)` |
| `pill-on-border` |  | `tint(#3a3346)` | `tint(#c9bdf2)` |
| `pill-off-text` |  | `#6f6d78` | `#8e8c96` |
| `pill-on-fill` |  | `tint(#4a4060)` | `tint(#e6dfff)` |
| `section-title` |  | `#d9d6e4` | `#4a4852` |
| `fader-cap-top` |  | `#4a4a50` | `#fbfbfd` |
| `fader-cap-bottom` |  | `#26262b` | `#dcdbe3` |
| `fader-cap-edge` |  | `#55555c` | `#b9b7c4` |
| `wheel-slice` |  | `#151517` | `#f0eff4` |
| `browser` |  | `#101112` | `#ffffff` |
| `scroll-thumb` |  | `#ffffff59` | `#00000052` |
| `scroll-thumb-active` |  | `#ffffff8c` | `#00000085` |
| `scroll-lane` |  | `#ffffff12` | `#00000010` |
| `row` |  | `#161819` | `#ffffff` |
| `row-alt-list` |  | `#101112` | `#f2f1f6` |
| `row-alt-player` |  | `#101112` | `#ffffff` |
| `control` |  | `#161618` | `#ffffff` |
| `control-pressed` |  | `#2c2c2f` | `#e2e0ea` |
| `border` | `line` | `#353538` | `#c9c7d3` |
| `automix` |  | `#b69cff` | `#6a4bd4` |
| `automix-ink` |  | `#1b1430` | `#ffffff` |
| `separator` |  | `#28282b` | `#d8d6e0` |
| `text` | `text` | `#f2f2f7` | `#16151b` |
| `text-dim` | `muted-text` | `#8e8e93` | `#5d5b69` |
| `label` |  | `#98989d` | `#5d5b69` |
| `knob` |  | `#1b1b1d` | `#ffffff` |
| `knob-rim` |  | `#4a4a4f` | `#b5b3c0` |
| `knob-arc` |  | `#0a84ff` | `#0060df` |
| `knob-ring` |  | `#3a3a3e` | `#d5d3de` |
| `knob-matte-hi` |  | `#4a4a50` | `#ffffff` |
| `knob-matte-lo` |  | `#2a2a2f` | `#dcdae4` |
| `fader-handle` |  | `#8e8e93` | `#6e6c7a` |
| `tick` |  | `#3e3e42` | `#b5b3c0` |
| `lilac` |  | `accent` | `accent` |
| `lilac-text` |  | `lilac` | `tint(#6a4bd4)` |
| `band-low` |  | `#c8372d` | `#b02f26` |
| `band-mid` |  | `#f0a830` | `#a86d0a` |
| `band-high` |  | `#b4e4ff` | `#2a78ad` |
| `wave-well` | `waveform-bg` | `#0d0d0e` | `#0d0d0e` |
| `edge` |  | `#000000` | `#c9c7d3` |
| `lilac-dim` |  | `tint(#b69cff99)` | `tint(#6a4bd499)` |
| `key-up` |  | `#ff9f0a` | `#c76a00` |
| `key-down` |  | `#5ac8fa` | `#1a7fb8` |
| `key-far` |  | `#8e8e93` | `#7a7885` |
| `stage-wanted` |  | `#f2909f` | `#c8364f` |
| `stage-inbox` |  | `#f2a26a` | `#c25e12` |
| `stage-prep` |  | `#ead070` | `#9a7400` |
| `stage-ready` |  | `#83d494` | `#1a7f37` |
| `health-clear` | `good` | `#83d494` | `#1a7f37` |
| `health-check` | `warning` | `#ead070` | `#9a7400` |
| `health-problem` |  | `#ff6961` | `#d70015` |
| `selection` | `selection` | `tint(#8c72d9)` | `tint(#7559cc)` |
| `selection-idle` |  | `#4a4a4d` | `#7a7885` |
| `on-selection` |  | `tint(#151329)` | `tint(#151329)` |
| `on-selection-dim` |  | `tint(#151329b0)` | `tint(#151329b0)` |
| `on-row-selection` |  | `#ffffff` | `#ffffff` |
| `on-row-selection-dim` |  | `#ffffffb0` | `#ffffffb0` |
| `deck1` | `deck-1` | `#0a84ff` | `#0060df` |
| `deck2` | `deck-2` | `#ff453a` | `#d70015` |
| `deck3` | `deck-3` | `#30d158` | `#1a7f37` |
| `deck4` | `deck-4` | `#ffd60a` | `#b88a00` |
| `mic` |  | `#ff9f0a` | `#c05600` |
| `task-paused` |  | `mic` | `mic` |
| `task-done` |  | `stage-ready` | `stage-ready` |
| `play` |  | `#f2f2f7` | `#16151b` |
| `cue` | `cue` | `#ff9f0a` | `#c05600` |
| `sync` |  | `#8e8e93` | `#5d5b69` |
| `loop` |  | `lilac` | `lilac` |
| `key` |  | `tint(#8e7cff)` | `tint(#6a4bd4)` |
| `danger` | `danger` | `#ff453a` | `#d70015` |
| `phase-tight` |  | `c-30d158` | `c-30d158` |
| `phase-close` |  | `c-ffd60a` | `c-ffd60a` |
| `phase-off` |  | `c-ff9f0a` | `c-ff9f0a` |
| `well` |  | `#0d0d0e` | `#eceaf1` |
| `menu-current-text` |  | `text` | `text` |
| `menu-hover-text` |  | `lilac-text` | `lilac-text` |
| `pad-fill` |  | `#1f2022` | `#ffffff` |
| `pad-fill-hover` |  | `#242527` | `#f6f5fa` |
| `pad-fill-lit` |  | `#2c2c32` | `#ebe7f7` |
| `pad-fill-empty` |  | `#1a1b1d` | `#f6f5f9` |
| `key-bed` |  | `#111113` | `#d6d5dc` |
| `key-hi-raised` |  | `#ffffff10` | `#ffffffb0` |
| `platter-top-raised` |  | `#232327` | `#f4f3f8` |
| `platter-bottom-raised` |  | `#131315` | `#e2e1e8` |
| `pad-line-empty` |  | `#26272a` | `#dedce6` |
| `jog-mark-top` |  | `#4a464f` | `#b4b1bd` |
| `jog-mark-bottom` |  | `#35323a` | `#9c99a6` |
| `pad-text` |  | `#9a9aa0` | `#5d5b69` |
| `tab-strip` |  | `#111113` | `#ebeaf0` |
| `tab-on` |  | `#3a3a40` | `#ffffff` |
| `glow` |  | `alpha(accent, 0.3)` | `alpha(accent, 0.3)` |
| `lit-fill` |  | `mix(pill, accent, 0.9)` | `mix(pill, accent, 0.9)` |
| `lit-fill-hover` |  | `mix(pill, accent, 0.84)` | `mix(pill, accent, 0.84)` |
| `play-lit` |  | `#30d158` | `#1f9d3a` |
| `cue-lit` |  | `#ffcc00` | `#b38600` |
| `n-000000` |  | `#000000` | `#ffffff` |
| `n-050506` |  | `#050506` | `#d2d2fc` |
| `n-0a0a0b` |  | `#0a0a0b` | `#e3e3fa` |
| `n-0b0b0c` |  | `#0b0b0c` | `#e4e4f9` |
| `n-0c0c0e` |  | `#0c0c0e` | `#d5d5f8` |
| `n-0e0e10` |  | `#0e0e10` | `#d8d8f7` |
| `n-101012` |  | `#101012` | `#dbdbf6` |
| `n-101112` |  | `#101112` | `#dbe8f6` |
| `n-111114` |  | `#111114` | `#d0d0f5` |
| `n-121214` |  | `#121214` | `#dcdcf5` |
| `n-141416` |  | `#141416` | `#dedef4` |
| `n-19191c` |  | `#19191c` | `#d7d7f1` |
| `n-1a1a1c` |  | `#1a1a1c` | `#e0e0f1` |
| `n-1c1c1e` |  | `#1c1c1e` | `#e0e0f0` |
| `n-1c1c1f` |  | `#1c1c1f` | `#d8d8f0` |
| `n-1d1d20` |  | `#1d1d20` | `#d9d9ef` |
| `n-1e1e21` |  | `#1e1e21` | `#d9d9ee` |
| `n-1e1f21` |  | `#1e1f21` | `#d9e0ee` |
| `n-1f1f22` |  | `#1f1f22` | `#d9d9ee` |
| `n-222225` |  | `#222225` | `#d9d9ec` |
| `n-232326` |  | `#232326` | `#d9d9ec` |
| `n-262629` |  | `#262629` | `#d9d9ea` |
| `n-26262a` |  | `#26262a` | `#d4d4ea` |
| `n-2a2a2d` |  | `#2a2a2d` | `#d9d9e8` |
| `n-2a2a2e` |  | `#2a2a2e` | `#d4d4e8` |
| `n-2a2b2e` |  | `#2a2b2e` | `#d4d9e8` |
| `n-2c2c2f` |  | `#2c2c2f` | `#d9d9e8` |
| `n-2c2c30` |  | `#2c2c30` | `#d4d4e7` |
| `n-2d2d33` |  | `#2d2d33` | `#cacae6` |
| `n-2e2e32` |  | `#2e2e32` | `#d4d4e6` |
| `n-2e2e33` |  | `#2e2e33` | `#cfcfe6` |
| `n-303034` |  | `#303034` | `#d3d3e5` |
| `n-333336` |  | `#333336` | `#d7d7e4` |
| `n-333337` |  | `#333337` | `#d3d3e3` |
| `n-36363b` |  | `#36363b` | `#cecee2` |
| `n-38383c` |  | `#38383c` | `#d2d2e1` |
| `n-3a3a3d` |  | `#3a3a3d` | `#d5d5e0` |
| `n-3a3a3e` |  | `#3a3a3e` | `#d2d2e0` |
| `n-3a3a3f` |  | `#3a3a3f` | `#cecee0` |
| `n-3c3c40` |  | `#3c3c40` | `#d1d1df` |
| `n-46464b` |  | `#46464b` | `#cbcbda` |
| `n-48484a` |  | `#48484a` | `#d4d4da` |
| `n-48484c` |  | `#48484c` | `#ceced9` |
| `n-4a4a4d` |  | `#4a4a4d` | `#d0d0d8` |
| `n-4a4a4f` |  | `#4a4a4f` | `#cacad8` |
| `n-505055` |  | `#505055` | `#c8c8d4` |
| `n-55555a` |  | `#55555a` | `#afafb9` |
| `n-58585d` |  | `#58585d` | `#adadb6` |
| `n-5a5a60` |  | `#5a5a60` | `#a8a8b3` |
| `n-5d5d5e` |  | `#5d5d5e` | `#b3b3b5` |
| `n-5f5f64` |  | `#5f5f64` | `#a7a7af` |
| `n-5f5f65` |  | `#5f5f65` | `#a4a4ae` |
| `n-6a6a70` |  | `#6a6a70` | `#9b9ba3` |
| `n-6a6a72` |  | `#6a6a72` | `#9696a1` |
| `n-6e6e73` |  | `#6e6e73` | `#9999a0` |
| `n-77777d` |  | `#77777d` | `#8f8f96` |
| `n-7a7a80` |  | `#7a7a80` | `#8c8c93` |
| `n-7c7c81` |  | `#7c7c81` | `#8d8d92` |
| `n-8a8a8f` |  | `#8a8a8f` | `#808084` |
| `n-8e8e93` |  | `#8e8e93` | `#7c7c80` |
| `n-98989d` |  | `#98989d` | `#737376` |
| `n-9e9ea3` |  | `#9e9ea3` | `#6d6d70` |
| `n-a0a0a8` |  | `#a0a0a8` | `#66666b` |
| `n-a1a1a6` |  | `#a1a1a6` | `#6a6a6d` |
| `n-a8a8ad` |  | `#a8a8ad` | `#636366` |
| `n-ff6b70` |  | `#ff6b70` | `#d93a40` |
| `n-6e58a8` |  | `tint(#6e58a8)` | `tint(#8c72d9)` |
| `n-2c2c31` |  | `#2c2c31` | `#d6d4e0` |
| `n-38373d` |  | `#38373d` | `#ebe9f3` |
| `n-313036` |  | `#313036` | `#e4e1f0` |
| `n-a9aaab` |  | `#a9aaab` | `#676868` |
| `n-b0b0b5` |  | `#b0b0b5` | `#5c5c5e` |
| `n-bbbbbb` |  | `#bbbbbb` | `#585858` |
| `n-c8c8cc` |  | `#c8c8cc` | `#464647` |
| `n-c8c8cd` |  | `#c8c8cd` | `#454546` |
| `n-d0d0d4` |  | `#d0d0d4` | `#3e3e3f` |
| `n-d1d1d6` |  | `#d1d1d6` | `#3c3c3d` |
| `n-d4d4d8` |  | `#d4d4d8` | `#3a3a3b` |
| `n-d8d8dc` |  | `#d8d8dc` | `#363637` |
| `n-dddddd` |  | `#dddddd` | `#363636` |
| `n-e4e4e8` |  | `#e4e4e8` | `#2b2b2b` |
| `n-f2f2f4` |  | `#f2f2f4` | `#1f1f1f` |
| `n-f2f2f7` |  | `#f2f2f7` | `#1c1c1c` |
| `n-ffffff` |  | `#ffffff` | `#141414` |
| `n-ffffff08` |  | `#ffffff08` | `#14141408` |
| `n-ffffff0a` |  | `#ffffff0a` | `#1414140a` |
| `n-ffffff0c` |  | `#ffffff0c` | `#1414140c` |
| `n-ffffff0d` |  | `#ffffff0d` | `#1414140d` |
| `n-ffffff10` |  | `#ffffff10` | `#14141410` |
| `n-ffffff12` |  | `#ffffff12` | `#14141412` |
| `n-ffffff14` |  | `#ffffff14` | `#14141414` |
| `n-ffffff18` |  | `#ffffff18` | `#14141418` |
| `n-ffffff1a` |  | `#ffffff1a` | `#1414141a` |
| `n-ffffff1c` |  | `#ffffff1c` | `#1414141c` |
| `n-ffffff1e` |  | `#ffffff1e` | `#1414141e` |
| `n-ffffff20` |  | `#ffffff20` | `#14141420` |
| `n-ffffff24` |  | `#ffffff24` | `#14141424` |
| `n-ffffff26` |  | `#ffffff26` | `#14141426` |
| `n-ffffff2e` |  | `#ffffff2e` | `#1414142e` |
| `n-ffffff30` |  | `#ffffff30` | `#14141430` |
| `n-ffffff40` |  | `#ffffff40` | `#14141440` |
| `n-ffffffa0` |  | `#ffffffa0` | `#141414a0` |
| `n-ffffffc0` |  | `#ffffffc0` | `#141414c0` |
| `n-ffffffd0` |  | `#ffffffd0` | `#141414d0` |
| `n-ffffffd8` |  | `#ffffffd8` | `#141414d8` |
| `n-ffffffe0` |  | `#ffffffe0` | `#141414e0` |
| `s-00000000` |  | `#00000000` | `#00000000` |
| `s-00000026` |  | `#00000026` | `#00000011` |
| `s-0000002a` |  | `#0000002a` | `#00000013` |
| `s-00000040` |  | `#00000040` | `#0000001d` |
| `s-00000060` |  | `#00000060` | `#0000002b` |
| `s-00000080` |  | `#00000080` | `#0000003a` |
| `s-00000090` |  | `#00000090` | `#00000041` |
| `s-000000a0` |  | `#000000a0` | `#00000048` |
| `s-000000a8` |  | `#000000a8` | `#0000004c` |
| `s-000000b0` |  | `#000000b0` | `#0000004f` |
| `s-000000c0` |  | `#000000c0` | `#00000056` |
| `c-30d158` |  | `#30d158` | `#1a7f37` |
| `c-4cd07d` |  | `#4cd07d` | `#1a7f37` |
| `c-5e5ce6` |  | `#5e5ce6` | `#4a48c8` |
| `c-64d2ff` |  | `#64d2ff` | `#0a7ab8` |
| `c-bf5af2` |  | `#bf5af2` | `#9a2fc4` |
| `c-cfc4ff` |  | `tint(#cfc4ff)` | `tint(#6a4bd4)` |
| `c-e0b050` |  | `#e0b050` | `#9a6a00` |
| `c-e5484d` |  | `#e5484d` | `#c62828` |
| `c-ff375f` |  | `#ff375f` | `#c8173f` |
| `c-ff453a` |  | `#ff453a` | `#d70015` |
| `c-ff6961` |  | `#ff6961` | `#c62828` |
| `c-ff6b5e` |  | `#ff6b5e` | `#c62828` |
| `c-ff6b6b` |  | `#ff6b6b` | `#c62828` |
| `c-ff9f0a` |  | `#ff9f0a` | `#b35900` |
| `c-ffd60a` |  | `#ffd60a` | `#a67c00` |
| `stem-kick` |  | `#c9444a` | `#c9444a` |
| `stem-hihat` |  | `#f4a08c` | `#f4a08c` |
| `stem-bass` |  | `#3e4a94` | `#3e4a94` |
| `stem-instru` |  | `#a58ae8` | `#a58ae8` |
| `stem-vocal` |  | `#f2cf6a` | `#f2cf6a` |
| `session-well` |  | `#0b0c0d` | `#c8c8d4` |
| `session-thumb` |  | `#c9cacd` | `#5d5b69` |
| `session-queued` |  | `#ffd166` | `#ffd166` |
| `session-solo` |  | `#5d8cc9` | `#5d8cc9` |
| `session-ink` |  | `#101112` | `#101112` |
| `session-progress` |  | `#101112aa` | `#101112aa` |
| `session-tag` |  | `#10111259` | `#10111259` |
| `session-tag-fill` |  | `#10111266` | `#10111266` |
| `session-kind` |  | `#10111299` | `#10111299` |
| `session-warning` |  | `#ffb340` | `#ffb340` |
| `session-meter-low` |  | `#4fc36a` | `#4fc36a` |
| `session-meter-mid` |  | `#7ee08a` | `#7ee08a` |
| `session-meter-high` |  | `#ffd166` | `#ffd166` |
| `session-meter-peak` |  | `#ff6b6b` | `#ff6b6b` |
| `scrim` |  | `#00000066` | `#00000066` |
| `scrim-deep` |  | `#00000088` | `#00000088` |
| `scope-grid` |  | `#ffffff12` | `#ffffff12` |
| `scope-level` |  | `#ffffff0d` | `#ffffff0d` |
| `scope-bars-line` |  | `#ffffffcc` | `#ffffffcc` |
| `scope-label` |  | `#ffffff73` | `#ffffff73` |
| `led-red` |  | `#ff453a` | `#ff453a` |
| `led-amber` |  | `#ff9f0a` | `#ff9f0a` |
| `led-yellow` |  | `#ffd60a` | `#ffd60a` |
| `led-green` |  | `#30d158` | `#30d158` |
| `led-blue` |  | `#0a84ff` | `#0a84ff` |
| `led-cyan` |  | `#64d2ff` | `#64d2ff` |
| `led-pink` |  | `#ff375f` | `#ff375f` |
| `led-purple` |  | `#bf5af2` | `#bf5af2` |
| `led-other` |  | `#e5e5ea` | `#e5e5ea` |
| `track-color-picture` |  | `#4a90e2` | `#4a90e2` |
| `field` |  | `#ffffff0f` | `#ffffffb3` |
| `field-active` |  | `#1e1e1eb3` | `#ffffff` |
| `field-border` |  | `#ffffff14` | `#0000001a` |
| `field-hint` |  | `#ffffff8b` | `#0000009e` |

## One-off colours

Single colours used in one or two places, named by their built-in Dark
value. They follow the nearest base colour like the others.

| Token | Dark | Light |
| --- | --- | --- |
| `f-000000` | `#000000` | `#000000` |
| `f-00000080` | `#00000080` | `#00000080` |
| `f-0000008c` | `#0000008c` | `#0000008c` |
| `f-00000099` | `#00000099` | `#00000099` |
| `f-000000d9` | `#000000d9` | `#000000d9` |
| `f-0050e0` | `#0050e0` | `#0050e0` |
| `f-c8372d` | `#c8372d` | `#c8372d` |
| `f-f0a830` | `#f0a830` | `#f0a830` |
| `f-b4e4ff` | `#b4e4ff` | `#b4e4ff` |
| `f-e8322a` | `#e8322a` | `#e8322a` |
| `f-3cd25a` | `#3cd25a` | `#3cd25a` |
| `f-3c82ff` | `#3c82ff` | `#3c82ff` |
| `f-007aff` | `#007aff` | `#007aff` |
| `f-08080a` | `#08080a` | `#08080a` |
| `f-08080a00` | `#08080a00` | `#08080a00` |
| `f-0c0c0e` | `#0c0c0e` | `#0c0c0e` |
| `f-101012` | `#101012` | `#101012` |
| `f-101112` | `#101112` | `#101112` |
| `f-111113` | `#111113` | `#111113` |
| `f-111114` | `#111114` | `#111114` |
| `f-121214` | `#121214` | `#121214` |
| `f-141416` | `#141416` | `#141416` |
| `f-151329` | `tint(#151329)` | `tint(#151329)` |
| `f-15140f` | `#15140f` | `#15140f` |
| `f-161819` | `#161819` | `#161819` |
| `f-1a1424` | `tint(#1a1424)` | `tint(#1a1424)` |
| `f-1a1426` | `tint(#1a1426)` | `tint(#1a1426)` |
| `f-1b1230` | `tint(#1b1230)` | `tint(#1b1230)` |
| `f-1c1c1e` | `#1c1c1e` | `#1c1c1e` |
| `f-1d1e23` | `#1d1e23` | `#1d1e23` |
| `f-1d7bff` | `#1d7bff` | `#1d7bff` |
| `f-1db954` | `#1db954` | `#1db954` |
| `f-1ed760` | `#1ed760` | `#1ed760` |
| `f-1f1f23` | `#1f1f23` | `#1f1f23` |
| `f-1fd6c1` | `#1fd6c1` | `#1fd6c1` |
| `f-22c7e0` | `#22c7e0` | `#22c7e0` |
| `f-232428` | `#232428` | `#232428` |
| `f-24252a` | `#24252a` | `#24252a` |
| `f-26272b` | `#26272b` | `#26272b` |
| `f-2a2236` | `tint(#2a2236)` | `tint(#2a2236)` |
| `f-2a2440` | `tint(#2a2440)` | `tint(#2a2440)` |
| `f-2a2533` | `tint(#2a2533)` | `tint(#2a2533)` |
| `f-2a2a2e` | `#2a2a2e` | `#2a2a2e` |
| `f-2c2c30` | `#2c2c30` | `#2c2c30` |
| `f-2d6a43` | `#2d6a43` | `#2d6a43` |
| `f-2e2e33` | `#2e2e33` | `#2e2e33` |
| `f-303034` | `#303034` | `#303034` |
| `f-30c158` | `#30c158` | `#30c158` |
| `f-30d158` | `#30d158` | `#30d158` |
| `f-314359` | `#314359` | `#314359` |
| `f-33d17a` | `#33d17a` | `#33d17a` |
| `f-34c759` | `#34c759` | `#34c759` |
| `f-36363a` | `#36363a` | `#36363a` |
| `f-3fd4ee` | `#3fd4ee` | `#3fd4ee` |
| `f-46464b` | `#46464b` | `#46464b` |
| `f-4a3f6e` | `tint(#4a3f6e)` | `tint(#4a3f6e)` |
| `f-4a4a4f` | `#4a4a4f` | `#4a4a4f` |
| `f-4a4c54` | `#4a4c54` | `#4a4c54` |
| `f-4cd07d` | `#4cd07d` | `#4cd07d` |
| `f-4fd1c5` | `#4fd1c5` | `#4fd1c5` |
| `f-5000ff` | `#5000ff` | `#5000ff` |
| `f-505055` | `#505055` | `#505055` |
| `f-55575f` | `#55575f` | `#55575f` |
| `f-5a4d80` | `tint(#5a4d80)` | `tint(#5a4d80)` |
| `f-5ac8fa` | `#5ac8fa` | `#5ac8fa` |
| `f-5b3fd1` | `tint(#5b3fd1)` | `tint(#5b3fd1)` |
| `f-5cb3f7` | `#5cb3f7` | `#5cb3f7` |
| `f-5e5ce6` | `#5e5ce6` | `#5e5ce6` |
| `f-62d6cd1f` | `#62d6cd1f` | `#62d6cd1f` |
| `f-63b3ed` | `#63b3ed` | `#63b3ed` |
| `f-63e6be` | `#63e6be` | `#63e6be` |
| `f-64d2ff` | `#64d2ff` | `#64d2ff` |
| `f-6a2d2d` | `#6a2d2d` | `#6a2d2d` |
| `f-6b6c70` | `#6b6c70` | `#6b6c70` |
| `f-7be495` | `#7be495` | `#7be495` |
| `f-7cc4ff` | `#7cc4ff` | `#7cc4ff` |
| `f-8a78c8` | `tint(#8a78c8)` | `tint(#8a78c8)` |
| `f-8c72d9` | `tint(#8c72d9)` | `tint(#8c72d9)` |
| `f-8d7ff5` | `#8d7ff5` | `#8d7ff5` |
| `f-8e8e93` | `#8e8e93` | `#8e8e93` |
| `f-8e8e94` | `#8e8e94` | `#8e8e94` |
| `f-98989d` | `#98989d` | `#98989d` |
| `f-9d9da3` | `#9d9da3` | `#9d9da3` |
| `f-a78bfa` | `tint(#a78bfa)` | `tint(#a78bfa)` |
| `f-af52de` | `#af52de` | `#af52de` |
| `f-b4e05a` | `#b4e05a` | `#b4e05a` |
| `f-b59aff1f` | `tint(#b59aff1f)` | `tint(#b59aff1f)` |
| `f-b5b5ba` | `#b5b5ba` | `#b5b5ba` |
| `f-b69cff` | `tint(#b69cff)` | `tint(#b69cff)` |
| `f-b69cff14` | `tint(#b69cff14)` | `tint(#b69cff14)` |
| `f-b69cff1c` | `tint(#b69cff1c)` | `tint(#b69cff1c)` |
| `f-b69cff40` | `tint(#b69cff40)` | `tint(#b69cff40)` |
| `f-b69cff55` | `tint(#b69cff55)` | `tint(#b69cff55)` |
| `f-b8b8bec0` | `#b8b8bec0` | `#b8b8bec0` |
| `f-bf5af2` | `#bf5af2` | `#bf5af2` |
| `f-c8c8cc` | `#c8c8cc` | `#c8c8cc` |
| `f-c9a27e` | `#c9a27e` | `#c9a27e` |
| `f-cdb9ff` | `tint(#cdb9ff)` | `tint(#cdb9ff)` |
| `f-d0d0d4` | `#d0d0d4` | `#d0d0d4` |
| `f-d13c41` | `#d13c41` | `#d13c41` |
| `f-d16be0` | `#d16be0` | `#d16be0` |
| `f-d4d4d8` | `#d4d4d8` | `#d4d4d8` |
| `f-d9263d` | `#d9263d` | `#d9263d` |
| `f-dddddd` | `#dddddd` | `#dddddd` |
| `f-e2e0ea` | `#e2e0ea` | `#e2e0ea` |
| `f-e2e2e6` | `#e2e2e6` | `#e2e2e6` |
| `f-e5484d` | `#e5484d` | `#e5484d` |
| `f-e64d00` | `#e64d00` | `#e64d00` |
| `f-ef3e6e` | `#ef3e6e` | `#ef3e6e` |
| `f-f0e8d0` | `#f0e8d0` | `#f0e8d0` |
| `f-f2cf45` | `#f2cf45` | `#f2cf45` |
| `f-f2f2f4` | `#f2f2f4` | `#f2f2f4` |
| `f-f2f2f7` | `#f2f2f7` | `#f2f2f7` |
| `f-f3bd671f` | `#f3bd671f` | `#f3bd671f` |
| `f-f4fbff` | `#f4fbff` | `#f4fbff` |
| `f-f577a81f` | `#f577a81f` | `#f577a81f` |
| `f-f5824a` | `#f5824a` | `#f5824a` |
| `f-f5a524` | `#f5a524` | `#f5a524` |
| `f-f78fb3` | `#f78fb3` | `#f78fb3` |
| `f-f8a000` | `#f8a000` | `#f8a000` |
| `f-fa2d48` | `#fa2d48` | `#fa2d48` |
| `f-fc5c7d` | `#fc5c7d` | `#fc5c7d` |
| `f-ff2d55` | `#ff2d55` | `#ff2d55` |
| `f-ff375f` | `#ff375f` | `#ff375f` |
| `f-ff3b30` | `#ff3b30` | `#ff3b30` |
| `f-ff453a` | `#ff453a` | `#ff453a` |
| `f-ff453a2a` | `#ff453a2a` | `#ff453a2a` |
| `f-ff5500` | `#ff5500` | `#ff5500` |
| `f-ff5e57` | `#ff5e57` | `#ff5e57` |
| `f-ff686f1f` | `#ff686f1f` | `#ff686f1f` |
| `f-ff6b5e` | `#ff6b5e` | `#ff6b5e` |
| `f-ff6b6b` | `#ff6b6b` | `#ff6b6b` |
| `f-ff7ae1` | `#ff7ae1` | `#ff7ae1` |
| `f-ff8fab` | `#ff8fab` | `#ff8fab` |
| `f-ff9500` | `#ff9500` | `#ff9500` |
| `f-ff9f0a` | `#ff9f0a` | `#ff9f0a` |
| `f-ff9f0a14` | `#ff9f0a14` | `#ff9f0a14` |
| `f-ff9f0a55` | `#ff9f0a55` | `#ff9f0a55` |
| `f-ff9f0a80` | `#ff9f0a80` | `#ff9f0a80` |
| `f-ffb347` | `#ffb347` | `#ffb347` |
| `f-ffcc00` | `#ffcc00` | `#ffcc00` |
| `f-ffd60a` | `#ffd60a` | `#ffd60a` |
| `f-ffe066` | `#ffe066` | `#ffe066` |
| `f-ffffff` | `#ffffff` | `#ffffff` |
| `f-ffffff08` | `#ffffff08` | `#ffffff08` |
| `f-ffffff10` | `#ffffff10` | `#ffffff10` |
| `f-ffffff12` | `#ffffff12` | `#ffffff12` |
| `f-ffffff1a` | `#ffffff1a` | `#ffffff1a` |
| `f-ffffff24` | `#ffffff24` | `#ffffff24` |
| `f-ffffff26` | `#ffffff26` | `#ffffff26` |
| `f-ffffff33` | `#ffffff33` | `#ffffff33` |
| `f-ffffff40` | `#ffffff40` | `#ffffff40` |
| `f-ffffff55` | `#ffffff55` | `#ffffff55` |
| `f-ffffff59` | `#ffffff59` | `#ffffff59` |
| `f-ffffff66` | `#ffffff66` | `#ffffff66` |
| `f-ffffff80` | `#ffffff80` | `#ffffff80` |
| `f-ffffffaa` | `#ffffffaa` | `#ffffffaa` |
| `f-ffffffb0` | `#ffffffb0` | `#ffffffb0` |
| `f-ffffffd0` | `#ffffffd0` | `#ffffffd0` |
| `f-ffffffd8` | `#ffffffd8` | `#ffffffd8` |
| `f-ffffffe0` | `#ffffffe0` | `#ffffffe0` |
| `f-ffffffe6` | `#ffffffe6` | `#ffffffe6` |

## openDJ Studio

A skin with `app = "studio"` in skin.toml styles openDJ Studio. It uses
the same base colours, except the deck colours, over Studio's own tokens.
Studio is Dark only.

| Token | Base colour | Dark |
| --- | --- | --- |
| `bg` | `background` | `#101112` |
| `panel` | `panel` | `#161819` |
| `panel-2` | `raised` | `#1b1d1f` |
| `slot` |  | `#1e2022` |
| `slot-hover` |  | `#26292b` |
| `line` | `line` | `#2a2d30` |
| `text` | `text` | `#e8e8ea` |
| `dim` | `muted-text` | `#8b8d91` |
| `faint` |  | `#55585c` |
| `accent` | `accent` | `#b69cff` |
| `accent-dark` |  | `tint(#8c72d9)` |
| `select` | `selection` | `#4a4a4d` |
| `playing` | `good` | `#7ee08a` |
| `queued` | `warning` | `#ffd166` |
| `effect` | `cue` | `#ff9f5a` |
| `midi-fx` |  | `#ffd166` |
| `return-a` |  | `#8c72d9` |
| `return-b` |  | `#5d8cc9` |
| `on-text` |  | `#101112` |
| `on-text-dim` |  | `alpha(on-text, 0.6)` |
| `on-text-soft` |  | `alpha(on-text, 0.8)` |
| `row` |  | `#161819` |
| `row-alt` |  | `#101112` |
| `row-selected-text` |  | `#ffffff` |
| `row-selected-dim` |  | `#ffffffcc` |
| `well` |  | `#0b0c0d` |
| `arrange-bg` |  | `#0c0d0e` |
| `arrange-ruler` |  | `#141517` |
| `tick` |  | `#2a2d30` |
| `tick-major` |  | `#3a3d42` |
| `lane` |  | `#121315` |
| `lane-head` |  | `#1b1d1f` |
| `clip-off` |  | `#2a2b2e` |
| `clip-off-bar` |  | `#3a3b3e` |
| `playhead` |  | `#ffffff` |
| `solo` |  | `#5d8cc9` |
| `solo-bright` |  | `#5aa9e6` |
| `arm` |  | `#e85d5d` |
| `danger` | `danger` | `#ff6b6b` |
| `recording` |  | `#d0453a` |
| `meter-low` |  | `#4fc36a` |
| `button-light` |  | `#c9cacd` |
| `loop-on` |  | `#d9d9dc` |
| `nav-text` |  | `#c4c5c8` |
| `popup-border` |  | `#3a3d41` |
| `shadow` |  | `#00000080` |
| `shade` |  | `#000000a0` |
| `veil` |  | `#101112a0` |
| `veil-strong` |  | `#101112aa` |
| `piano-key-white` |  | `#e3e1ea` |
| `piano-key-black` |  | `#2a2c2f` |
| `piano-key-line` |  | `#121314` |
| `grid-bg` | `waveform-bg` | `#141516` |
| `grid-row` |  | `#1b1d1f` |
| `grid-row-black` |  | `#161718` |
| `grid-root` |  | `tint(#221f2b)` |
| `grid-shade` |  | `#00000050` |
| `grid-line` |  | `#1f2123` |
| `grid-beat` |  | `#2a2d30` |
| `grid-bar` |  | `#3b3e42` |
| `note-edge` |  | `#00000073` |
| `note-selected` |  | `#ffffff` |
| `velocity-bg` |  | `#131415` |
