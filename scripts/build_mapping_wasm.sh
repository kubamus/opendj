#!/usr/bin/env bash
# Builds crates/mapping-wasm into website/functions/api/mappings/_mapping.wasm,
# the validator the mapping directory's submit Function runs, and records the
# sources it came from in _mapping.wasm.sources. `--check` fails when the
# committed module is older than crates/mapping or crates/mapping-wasm (CI).
set -euo pipefail
cd "$(dirname "$0")/.."
out=website/functions/api/mappings
sources() {
  find crates/mapping/src crates/mapping/Cargo.toml crates/mapping-wasm/src crates/mapping-wasm/Cargo.toml \
    -type f | LC_ALL=C sort | xargs sha256sum | sha256sum | cut -d' ' -f1
}
if [[ "${1:-}" == "--check" ]]; then
  if [[ "$(sources)" != "$(cat "$out/_mapping.wasm.sources")" ]]; then
    echo "$out/_mapping.wasm is out of date: run scripts/build_mapping_wasm.sh" >&2
    exit 1
  fi
  exit 0
fi
rustup target add wasm32-unknown-unknown >/dev/null
CARGO_PROFILE_RELEASE_OPT_LEVEL=s CARGO_PROFILE_RELEASE_LTO=true CARGO_PROFILE_RELEASE_STRIP=true \
  CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1 CARGO_PROFILE_RELEASE_PANIC=abort CARGO_PROFILE_RELEASE_DEBUG=false \
  cargo build -p opendj-mapping-wasm --target wasm32-unknown-unknown --release
cp target/wasm32-unknown-unknown/release/opendj_mapping_wasm.wasm "$out/_mapping.wasm"
sources > "$out/_mapping.wasm.sources"
echo "Wrote $out/_mapping.wasm ($(wc -c < "$out/_mapping.wasm") bytes)"
