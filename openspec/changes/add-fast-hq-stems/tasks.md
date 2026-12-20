# Tasks

## 0. HTDemucs on the CPU

- [x] 0.1 HTDemucs's network as an ONNX graph with fp16 weights (`scripts/models/convert_htdemucs_onnx.py --split`), run on the CPU with rten whenever high-quality stems use the CPU, burn's CPU back end as the fallback; about 25 times as fast, the same stems (from Windows test results on issue #1724)
- [x] 0.2 Publish `htdemucs.onnx` and `htdemucs.f16` to the `stem-models` release

## 1. SCNet and the numbers

- [ ] 1.1 `scripts/models/convert_scnet.py`: SCNet-large checkpoint to safetensors with 8-bit weights and scales; SHA-256 in `scripts/models/SHA256SUMS`
- [ ] 1.2 SCNet in `crates/separation` (CPU and wgpu); test against the reference implementation's stems on a short mix
- [ ] 1.3 `stem-bench --scnet`: speed and SDR against HTDemucs on the same tracks, on Linux CPU, a Mac and (with a tester) a Windows PC with built-in graphics; ship only if SCNet is clearly faster on CPU at about the same quality

## 2. In the app

- [ ] 2.1 Publish SCNet to the `stem-models` release with its licence; add it to `MODELS`
- [ ] 2.2 Settings › Analysis › Stem quality (Auto, Best, Fast) and Auto's choice by GPU kind
- [ ] 2.3 Cached HQ stems remember their model; a changed setting re-separates on the next analyse or load
- [ ] 2.4 Automatic HQ stems on CPU-only machines with SCNet, if 1.3 shows it is quick enough
- [ ] 2.5 While a stem model downloads, its HQ stems row in the Background panel says so with the size ("Downloading the stem model (45 MB)…"), as word timing does for Whisper
- [ ] 2.6 Settings › Analysis list of downloaded models with size and Remove
- [ ] 2.7 About credits: SCNet (MIT, starrytong)
- [ ] 2.8 User guide: Stem quality and the models list in `website/docs/src/content/docs/guide/stems.md`
