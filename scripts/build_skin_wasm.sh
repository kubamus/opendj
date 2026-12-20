#!/usr/bin/env bash
# Builds crates/skin-wasm into website/functions/api/skins/_skin.wasm, the
# checker the skin gallery's upload Function runs, and records the sources it
# came from in _skin.wasm.sources. `--check` fails when the committed module
# is older than crates/skin or crates/skin-wasm (CI).
set -euo pipefail
cd "$(dirname "$0")/.."
out=website/functions/api/skins
sources() {
  find crates/skin/src crates/skin/samples crates/skin/tokens.toml crates/skin/studio-tokens.toml crates/skin/style.toml crates/skin/Cargo.toml \
    crates/skin-wasm/src crates/skin-wasm/Cargo.toml \
    -type f | LC_ALL=C sort | xargs sha256sum | sha256sum | cut -d' ' -f1
}
if [[ "${1:-}" == "--check" ]]; then
  if [[ "$(sources)" != "$(cat "$out/_skin.wasm.sources")" ]]; then
    echo "$out/_skin.wasm is out of date: run scripts/build_skin_wasm.sh" >&2
    exit 1
  fi
  exit 0
fi
rustup target add wasm32-unknown-unknown >/dev/null
CARGO_PROFILE_RELEASE_OPT_LEVEL=s CARGO_PROFILE_RELEASE_LTO=true CARGO_PROFILE_RELEASE_STRIP=true \
  CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1 CARGO_PROFILE_RELEASE_PANIC=abort CARGO_PROFILE_RELEASE_DEBUG=false \
  cargo build -p opendj-skin-wasm --target wasm32-unknown-unknown --release
cp target/wasm32-unknown-unknown/release/opendj_skin_wasm.wasm "$out/_skin.wasm"
sources > "$out/_skin.wasm.sources"
echo "Wrote $out/_skin.wasm ($(wc -c < "$out/_skin.wasm") bytes)"
