## ADDED Requirements

### Requirement: Stem quality
Settings › Analysis SHALL offer **Stem quality** with Auto, Best and Fast. Best SHALL make high-quality stems with HTDemucs and Fast with SCNet. Auto SHALL use HTDemucs on Macs and on dedicated graphics cards, and SCNet on built-in graphics or when no GPU works. Cached stems SHALL remember which model made them. A changed setting SHALL apply the next time a track is analysed or loaded, never to stems already playing.

#### Scenario: Laptop with built-in graphics
- **WHEN** a DJ on a Windows laptop with only built-in graphics leaves Stem quality on Auto and analyses a track
- **THEN** its high-quality stems are made with SCNet

#### Scenario: Asking for the best
- **WHEN** the DJ sets Stem quality to Best on the same laptop and loads a track whose stems SCNet made
- **THEN** the deck plays the SCNet stems now and HTDemucs stems are made for it in the background

### Requirement: Downloaded models
Settings › Analysis SHALL list each stem, beat and word-timing model that has been downloaded, with its size and a Remove button. A model SHALL download in the background without asking the first time it is needed, and the Background panel SHALL say it is downloading that model and its size. A removed model SHALL download again the next time it is needed.

#### Scenario: First Fast separation
- **WHEN** a DJ analyses a track with Stem quality on Fast and SCNet is not downloaded yet
- **THEN** the Background panel shows "Downloading the stem model (45 MB)…" on that track's HQ stems row, then its separation progress

#### Scenario: Removing a model
- **WHEN** the DJ removes SCNet from the list
- **THEN** its file is deleted, the list no longer shows it, and the next Fast separation downloads it again
