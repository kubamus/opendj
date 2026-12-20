// The checker from crates/skin-wasm, built by scripts/build_skin_wasm.sh.
// Cloudflare's bundler turns a .wasm import into a WebAssembly.Module.
import module from "./_skin.wasm";
export default module;
