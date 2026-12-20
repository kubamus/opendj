# Tasks

## 1. Build

- [x] 1.1 Waveform crate: `Quality` High or Low per view; Low skips the close-up wave and RGB's white attacks and draws scrolling views at one pixel per point
- [x] 1.2 Settings › Appearance › Waveforms: Quality row (Auto, High, Low), saved; Auto starts Low on a CPU adapter or one remembered as slow, else tests the first 10 s of play and steps down when over 5% of frames take more than 16.7 ms; picking Auto again tests again
- [x] 1.3 Low redraws moving waveforms at most 60 times a second; the frame log names the quality
- [x] 1.4 User guide: the Quality row

## Workflow follow-up

- Archive the change once its last PR is merged, so the main specs take its requirements.
