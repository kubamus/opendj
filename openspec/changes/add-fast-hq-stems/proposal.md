# Proposal

Planned for: **v0.9.9** (issue #1724)

## Why

High-quality stems use HTDemucs. On a Mac (Core ML) or a PC with a dedicated graphics card that is quick, but on a PC with only built-in graphics or no working GPU it takes minutes a track, so openDJ does not make HQ stems automatically there at all. Issue #1724 asks for more stem models and better CPU and built-in graphics speed.

SCNet (Tong et al., 2024) separates the same four stems at about HTDemucs's quality in about half its CPU time. Its released weights are MIT (confirmed by the author in starrytong/SCNet#35). The large checkpoint is 45 MB stored as 8-bit weights, within 0.01 dB of the full-precision model. That makes it the right second HQ model for low-end machines.

The other models the issue names were looked at and left out for now. BS-RoFormer and Mel-Band RoFormer score higher but are 257 to 464 MB and several times slower than HTDemucs, the opposite of what low-end machines need. Mel-Band RoFormer models are vocals only, and BS-RoFormer is patented in the US (12542148). Importing any model is also out, because each model family needs its own audio preparation and chunking, and a checkpoint's licence is hard for a DJ to judge.

## What Changes

- **HTDemucs on the CPU first.** Windows test results on issue #1724 showed burn's CPU back end running HTDemucs at about 0.08x real time, and the same network through an ONNX runtime about 25 times as fast. The CPU path now runs HTDemucs as an ONNX graph on rten (pure Rust, already used for beat detection), with the same stems. SCNet's case below is measured against this, not against burn's CPU back end.
- **SCNet in openDJ.** SCNet-large runs in `crates/separation` on the same back-ends as HTDemucs (CPU and wgpu). It is converted once from the published checkpoint to safetensors with 8-bit weights that are expanded when it loads. Its stems are checked against the reference implementation's output.
- **Measured before it ships.** stem-bench times SCNet against HTDemucs and scores both on the same tracks, on Linux CPU, a Mac and a Windows PC with built-in graphics. SCNet ships only if it is clearly faster on CPU at about the same quality.
- **Stem quality setting.** Settings › Analysis gets **Stem quality**: Auto, Best or Fast. Best is HTDemucs and Fast is SCNet. Auto picks HTDemucs on Macs and on dedicated graphics cards, and SCNet on built-in graphics and CPU only.
- **HQ stems on low-end machines.** With SCNet, analysing or loading a track makes HQ stems automatically on CPU-only machines too, when the measurements show it is quick enough.
- **Cache per model.** Cached HQ stems remember which model made them. Changing the setting re-separates only when a track is next analysed or loaded.
- **Downloads.** SCNet downloads in the background the first time it is needed, like the other models, with no question asked; its HQ stems row in the Background panel says it is downloading the model and its size. It comes from the `stem-models` release with its SHA-256 and licence. Settings › Analysis lists each downloaded model with its size and a Remove button.
- **Credit.** The About credits and the stem-models release list SCNet (MIT, starrytong).

## Out of scope

- BS-RoFormer, Mel-Band RoFormer and other large models (maybe a later Max quality download for GPUs if DJs ask).
- Importing any model file, from Hugging Face or elsewhere.
- ONNX Runtime and OpenVINO back-ends, which wait for a Windows tester.
- SCNet on Core ML: Macs keep HTDemucs.
- Instant stems on load stay on Spleeter.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `stems`: a second high-quality model, a Stem quality setting, and the list of downloaded models.

## Impact

- Separation: new `scnet` module (CPU and wgpu), 8-bit weight loading.
- Engine: `separation.rs` (model choice, `MODELS` entry, cache key, automatic HQ on CPU).
- App: Settings › Analysis (Stem quality, Models list), About credits.
- Tools: `scripts/models/convert_scnet.py`, `stem-bench --scnet`, `.github/workflows/stem-models.yml`.
- Docs: `website/docs/src/content/docs/guide/stems.md`.
