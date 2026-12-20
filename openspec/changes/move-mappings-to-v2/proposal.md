# Proposal

Planned for: **v1.0 · Ready for any DJ switching over** (issue #1559, a user request, 2026-12-09). Builds on add-open-mapping-spec (#1393).

## Why

openDJ's 230 bundled mappings (213 MIDI, 17 HID) are Mixxx files with their JavaScript. Only the two Xone K2 mappings are version 2. `opendj mapping convert` reads a Mixxx file one to one, so 26,930 of the 38,139 MIDI rows (71%) stay `js` rows that name a function and say nothing about what the control does: the Map MIDI table, the Gear page's change list and AI tools can't read them, and a DJ can't change them without JavaScript.

Measured 2026-12-09: 12 mappings have no script of their own, 62 have under 300 lines, 103 have 300-1,500 and 36 more than that.

## What Changes

- **Lifting converter.** `opendj mapping convert` turns a Mixxx handler into a plain `bind` row when the handler only sets one app control the way a binding would. It runs the mapping instead of reading the script: each scripted message is sent with press and release (or a sweep for knobs), and a handler that writes one control, reads no other, starts no timer and leaves the script's own objects alone is a candidate. The original and the lifted mapping then run side by side over every message, also with each SHIFT or mode button held and let go; a candidate that leaves any control or MIDI output different stays a script. `--keep-scripts` turns it off.
- **Control names for free.** Converting a bundled Mixxx file picks up the device file made from it in `res/controllers/devices`, so rows read `deck1.play` rather than `90 0B`.
- **Folders.** `opendj mapping convert <folder|files…> --out-dir <folder>` converts many files, copies the scripts they still use and prints a table: rows, script rows before and after, rows named.
- **Spec fix.** Rows with no `if` on one control all act (as every binding of a Mixxx mapping on one message does); on a tie between rows with conditions the last listed still acts. Found while checking a converted DDJ-FLX4 against the original: 26 bundled mappings bind two controls to one message.
- **Moving the bundled mappings** in batches, each checked against its Mixxx original by the same side-by-side run, supported controllers first. A mapping moves when the check passes; the Mixxx file can still be written from it with `--to mixxx`.
- **Taking over what scripts still do**, controller by controller: SHIFT and pad modes as modifiers and conditions, LEDs as light rows, with jog wheels and screens left to scripts until the spec has rows for them.

## Impact

- Code: `crates/controllers/src/lift.rs` (new), `controller.rs`, `host.rs`, `script.rs` (reads and script state for the lifter), `rows.rs`; `crates/mapping/src/simulate.rs`; `crates/mcp/src/mapping_cli.rs`.
- Spec: controller mappings page (Rows: which row acts), changelog.
- Files: `res/controllers` gains `.opendj-mapping` files as mappings move.
