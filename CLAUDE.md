# Notes for coding agents

Follow [CONTRIBUTING.md](CONTRIBUTING.md). The rules agents most often miss:

- Every PR body links its issue with `Fixes #N` (finishes it) or `Part of #N` (one step of it). No issue yet: open one, or say why none is needed.
- When the last `Part of #N` PR merges, comment on the issue with what shipped and the release, and close it.
- Issues, PRs, commits and comments carry only technical details: never name the user or write "<name> asked"; say "a user request" if needed.
- Turn on auto-merge (squash) for a PR that is ready when you open it, so it lands once `test` and `dependencies` pass; leave it off while it waits on the user's decision or testing.
- Every PR and issue gets a milestone that matches `openspec/roadmap.md`.
- When an OpenSpec change's step ships, tick it in `openspec/changes/<name>/tasks.md` in the same PR. Don't write progress ("in progress", "built", PR numbers) in `openspec/roadmap.md`: `scripts/roadmap.py` works it out from `tasks.md`. Edit the roadmap only to add a change or move it between releases.
- Feature or behaviour changes follow [CONTRIBUTING.md](CONTRIBUTING.md#planning-a-feature): check `openspec/changes/` for the change before writing code; if there isn't one, propose it (the `openspec-propose` skill, or the three files in an existing change's shape) and list it in `openspec/roadmap.md`. Bug fixes, typos and tooling or benchmark tweaks don't need one.

## Check your work

Run what CI runs, smallest first. Formatting and the crates you touched are quick; the app crate is not.

- `cargo fmt --all --check`
- `cargo clippy -p <crate> --all-targets -- -D warnings` and `cargo test -p <crate>` for each crate you changed (package names are `opendj-<folder>`, the app is `opendj`, the benches keep their folder name).
- Only when you changed `crates/app` or `crates/ui`: `cargo clippy -p opendj --all-targets -j1 -- -D warnings`, then `cargo test -p opendj`. They build the Slint UI, about 16.5 GB of memory; never use `cargo clippy --workspace` without `--exclude opendj --exclude opendj-ui`.
- Web page of the phone remote: `node --test crates/remote/tests/*.test.cjs`.
- Waveform shader changes: `cargo run --release -p opendj-waveform --example frame_bench`.
- To look at a UI change on a machine without a display or GPU: `SLINT_WGPU_CPU=1 xvfb-run cargo run --profile fast --bin opendj`.

A bug fix starts with a test that fails without the fix, where the code allows one. A PR that touches an area in CONTRIBUTING "Quality targets" puts its before and after numbers under `## Review`.

## Reviewers

Four reviewer roles live in `.claude/agents/`. Each is a fresh agent that didn't write the change, with its own checklist; it reports findings and edits nothing. In Claude Code run one as a subagent by its name; in other tools, give a new agent the file as its instructions.

- `audio-reviewer`: dropouts, clicks, audio-thread safety, background work, frame time. Run it when the PR touches `engine`, `studio-engine`, `separation`, `timecode`, `waveform`, `plugin-host`, `plugins`, `controllers`, or audio, analysis or per-frame code in `app`.
- `ui-reviewer`: shared controls, Theme tokens, icons, tooltips, wording, sizes, Light mode and skins. Run it when the PR touches `crates/app/ui`, `crates/skin`, Studio's UI, the tablet or remote pages, or text a DJ reads.
- `stems-reviewer`: stem quality, disk space, CPU/GPU time, background pausing and how Settings explain stems, against the Stems row of CONTRIBUTING "Quality targets". Run it when the PR touches `separation`, the engine's `stems.rs` or `separation.rs`, the stems cache, `scripts/models` or the Stems settings; it also writes the trade-off report before a new stem model ships.
- `architect`: reuse, crate boundaries, threads, data migrations, platforms, PR steps, licences. Run it on a new OpenSpec change before any code, and on a PR that spans three or more crates or adds a crate, file format or dependency.

Run the ones that apply once the checks above pass and before marking the PR ready. Fix the findings or answer them under `## Review` in the PR body, one line each. Skip reviewers for docs-only, mapping-only and one-line changes.

## Where code lives (`crates/`)

- `app`: the desktop app (Rust); `ui`: its Slint skin compiled to Rust (the `.slint` files are in `crates/app/ui`).
- `engine`: decks, mixer, output; `control`: named `[Group],key` controls everything talks through.
- `library`: SQLite library; `export`: Pioneer and Engine DJ USB sticks.
- `controllers`, `mapping`: MIDI/HID controllers and mapping files; `script`: openDJscript actions; `osc`, `remote`, `tablet`, `push`: other ways to control it.
- `waveform`: wgpu waveforms; `separation`: stems; `timecode`: DVS; `broadcast`: streaming out; `plugin-host`, `plugins`: audio plugins and stores.
- `studio`, `studio-engine`: openDJ Studio (DAW) and the Session deck; `mcp`: CLI and MCP server; `skin`: theme tokens; `i18n`: interface languages (the files are in `crates/app/translations`).
- `*-bench`, `*-wasm`, `karaoke-render`: benchmarks, website builds and rendered checks.

Adding a controller: follow [Writing a controller mapping](website/docs/src/content/docs/dev/controller-mappings.md).

## Controller mappings (for AI tools)

- Spec: `website/docs/src/content/docs/spec/controller-mappings.md`; schemas: `website/schema/controller-mapping/2/{device,mapping}.json`.
- Name controls from the controller's device file in `res/controllers/devices/`, never invent names. Files with `"generated": false` were checked by hand: edit them, don't regenerate.
- Check your work with `opendj mapping validate <file>` and `opendj mapping test <file> <recording>`; convert other apps' files with `opendj mapping convert`.
- Prefer plain rows, modifiers and conditions over JavaScript: shared mappings with scripts wait for a maintainer review.
