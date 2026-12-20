# Contributing to openDJ

Thanks for helping. A few rules keep the issue tracker and the releases in step.

## Building while you work

`cargo run --release` builds what we ship, but every change recompiles the whole app with full optimisation, which takes minutes. A plain `cargo run` compiles quickly but runs too slowly to judge audio or the UI. For day-to-day work use the `fast` profile:

```sh
cargo run --profile fast --bin opendj
```

The first build takes about as long as a release build. After that, dependencies stay cached at full speed and openDJ's own crates rebuild incrementally, so a change to one file is ready in a fraction of the time and still plays smoothly. Builds land in `target/fast/`. Check performance-sensitive changes (audio, waveforms) with `--release` before you open the PR.

The built-in skin's `.slint` files (`crates/app/ui`) compile to close to a million lines of Rust, in a crate of their own (`crates/ui`). A change to the app's Rust leaves that crate alone and rebuilds in seconds; a change to a `.slint` file recompiles it, which takes minutes. To work on the UI without those rebuilds, run with Slint's live preview: the window loads the `.slint` files at run time and redraws as you save them.

```sh
SLINT_LIVE_PREVIEW=1 cargo run --profile fast --bin opendj --features slint/live-preview
```

Live preview is for layout and look: the interpreted UI runs slower than the compiled one, and a renamed property or callback needs a normal rebuild. Leave the feature out of `Cargo.toml`.

## Pull requests

- **Link the issue.** Every pull request body names the issue it works on:
  - `Fixes #N` when the PR finishes the issue. GitHub closes the issue when the PR merges.
  - `Part of #N` when it is one step of a bigger issue. Leave a short comment on the issue when the last step lands, saying what shipped and in which release, and close it.
  - If there is no issue yet, open one first (or say in the PR why it doesn't need one, for example a typo fix or a release-notes PR).
- **Set a milestone** on every PR and issue (v0.4, v0.5, …), following `openspec/roadmap.md`.
- **Technical details only.** Issues, PR bodies, commit messages and comments describe the change, not who asked for it. Don't name people or write "X asked for this"; say "a user request" if the origin matters.
- Keep a PR to one change. Pull requests are squash-merged.
- **Enable auto-merge** (squash) when you open a PR that is ready, so it merges as soon as its required checks pass; leave it off only for a PR that waits on a decision or a test by hand. Keep an open PR current by merging `main` into it when `main` moves, and avoid stacking PRs on each other unless one really needs the other. (CI also runs on `merge_group`, ready for a merge queue if the repository moves to an organization, where GitHub offers one.)
- **A PR built on another PR** (only when it really needs it): once the first one is squash-merged, its commits are no longer in `main`, so merging `main` into the second branch conflicts on every line the first one touched. Replay only your own commits instead: `git rebase --onto origin/main <last commit of the first PR's branch> && git push --force-with-lease`.
- **Lists everyone appends to** (`openspec/roadmap.md`, `supported-controls.txt`) merge with git's union driver (see `.gitattributes`), so a local `git merge origin/main` keeps both sides. Settings code goes in its section's file under `crates/app/src/prefs/`. Deck UI goes in its part's file (`crates/app/ui/deck_pads.slint`, `deck_header.slint`, `deck_instrument.slint` and the other `deck_*.slint` files); `deck.slint` keeps only the `Deck` component and re-exports what other screens (and `crates/tablet/ui`) import, so their imports stay as they are.
- Before pushing, run `cargo fmt --all --check`, then `cargo clippy -p <crate> --all-targets -- -D warnings` and `cargo test -p <crate>` for the crates you changed. The app crate (`opendj`) builds the whole Slint UI, about 16.5 GB of memory: check it with `-j1`, and leave it out of workspace-wide runs (`--exclude opendj --exclude opendj-ui`). The full list is in [AGENTS.md](AGENTS.md#check-your-work).
- If the change alters what a DJ sees, update the matching page in `website/docs/src/content/docs/guide`. If it adds controls, regenerate `website/docs/supported-controls.txt`.
- Docs pages are Markdown with a `title:` front matter in place of a `#` heading. Link to other pages by file (`[Looping](looping.md#loop-rolls)`); the build turns that into the page's address and fails on a broken link. A new page also goes in the sidebar list in `website/docs/astro.config.mjs`.

## UI

- **Use the shared controls.** Power buttons, ‹ › stepper pills, value pills with titled lists, arc knobs and section titles live in `crates/app/ui/pills.slint` and `controls.slint`. Use them rather than drawing a new one in a screen's file; if a screen needs a variant, add it to the shared component.
- **Colours and control styles come from `Theme`.** Add no hex colour literals outside the token table: a new colour is a token in `crates/skin/tokens.toml` (Dark and Light value), then `scripts/skin_tokens.py` writes it into `theme.slint`; corners are `Theme.radius`, `Theme.small-radius`, `Theme.pad-radius` or `Theme.corner(4px)` (scaled by a skin's roundness), never a bare `border-radius: 4px`; when you touch a screen, move the literals in the part you change onto tokens. This keeps Light mode and skins (`openspec/changes/add-skin-format`) reaching every screen.
- **Icons are SVG files, not inline paths.** A new icon is `crates/app/ui/icons/<name>.svg`, drawn white and named after what it means (`play`, `folder`), then `scripts/skin_icons.py` adds it to the `Icons` global; draw it with `Image { source: Icons.<name>; colorize: <a Theme colour>; }` so skins can replace it (`openspec/changes/add-skin-assets`). Keep `Path` for shapes drawn from data (meters, arcs, scopes).

## Frame time

- **Target:** the window draws a frame in 16.7 ms or less (60 Hz) at the 95th percentile, and all its waveforms together take 4 ms or less of that on a machine with a GPU. The app's frame log (every 10 s while playing) shows both: `window drawing` and the waveforms' `drawing`.
- **Waveform shader changes are timed in CI.** The `waveform-bench` job runs `crates/waveform/examples/frame_bench.rs` (4 decks and 2 close-up decks at 1080p) on lavapipe, a software driver like the one computers without a working GPU fall back to, for main and the pull request, and fails if a layout draws more than 15% slower. Run it yourself with `cargo run --release -p opendj-waveform --example frame_bench`.
- Work out per column (or per frame on the CPU) what doesn't change down a column; the fragment shader runs for every pixel.

## Issues

- Bugs and feature ideas: use the issue templates.
- Tester calls (for example a controller we don't own) stay open until someone has tried the hardware.

## Release notes

`docs/release-notes.md` becomes the release's page on GitHub. Start it with a short **Highlights** block that a visitor can take in at a glance, then the summary paragraph and the full list:

```markdown
## Highlights

![openDJ 0.9.8](https://raw.githubusercontent.com/openwave-studio/opendj/main/docs/screenshot.jpg)

- 🎛️ **The biggest change** in one line.
- 🧭 **The second one.**
- 🎨 **The third one.**

[Download](https://opendj.app/download/) · [Discord](https://discord.gg/Q628RYTCy) · [Full notes below](#whats-new)

---
```

Three lines at most, each a thing a DJ would notice, with a picture or GIF of the newest feature when there is one.

Store listings in `packaging/` (Homebrew cask, winget, Flatpak) carry the version and checksums of a release; after a release, bump them or let the stores' bots do it.
