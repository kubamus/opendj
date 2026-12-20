// The validator from crates/mapping-wasm, built by scripts/build_mapping_wasm.sh.
// Cloudflare's bundler turns a .wasm import into a WebAssembly.Module.
import module from "./_mapping.wasm";
export default module;
