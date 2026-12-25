# Tasks

## 1. Build

- [x] 1.1 Engine: energy meter (8 s windows every 4 s: loudness, loudness range, onsets, spectral flux, low share; model 4 anchors and weights; body score; curve) in analysis and the analysis cache; tests on synthetic audio
- [x] 1.2 Engine example `energy_bench`: prints the rating, score and loudness range of files, to compare with Euphoria and a DJ's own ratings
- [x] 1.3 Library: `tracks.energy`, `tracks.lufs`, `tracks.loudness_range` saved from analysis; set stage from library percentiles; `energy:` and `stage:` searches and smart-list rules; Energy scale (Fixed | My library); tests
- [x] 1.4 Browser: Energy and Set Stage columns; Info panel lines; Settings › Analysis Energy scale; background energy pass for tracks analysed before
- [x] 1.5 Docs: "How energy is rated" page with the method, its source and its limits
- [ ] 1.6 Checked on a Mac: ratings match Euphoria's on the same files; compared with the DJ's stars and stage tags

## Workflow follow-up

- Archive the change once its last PR is merged, so the main specs take its requirements.
