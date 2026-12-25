## ADDED Requirements

### Requirement: Energy rating
Analysis SHALL rate each track's energy from 1 to 10 the way Euphoria's energy model 4 describes it: every 4 s, an 8 s window of the mono mix SHALL be measured (integrated loudness, loudness range, onsets per second, spectral flux, low-frequency share), each measure scored between its fixed anchors, the scores averaged with the model's weights, stretched from 0.1-0.9 and cut into ten steps. A track's score SHALL be the mean score of its body, the windows at most 6 LU below the loudness its loudest tenth of windows reaches, and the window ratings SHALL be kept as its energy curve. The whole track's loudness range SHALL be kept too. Silent audio and audio shorter than 1 s SHALL have no energy.

#### Scenario: A calm and a dense track
- **WHEN** a soft held pad and loud, dense drums are analysed
- **THEN** the pad rates 1 to 3 and the drums 6 or more

#### Scenario: A quiet intro
- **WHEN** a track opens with 40 s of quiet pad before its main part
- **THEN** it rates the same as its main part alone, and its curve shows the intro lower

#### Scenario: The same as Euphoria
- **WHEN** the same files are rated by `energy_bench` and by Euphoria's `analyze`
- **THEN** the ratings agree on nearly every file and differ by at most one step otherwise

#### Scenario: Older analyses
- **WHEN** Energy is turned on and a track analysed before energy was measured is loaded
- **THEN** its cached analysis loads without energy, and a background pass measures it from the audio

#### Scenario: Energy off
- **WHEN** Settings › Analysis › Energy is Off (the default)
- **THEN** analysis measures no energy and the Energy and Set Stage columns stay empty
