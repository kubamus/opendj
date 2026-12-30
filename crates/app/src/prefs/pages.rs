//! Building the Settings pages: which rows a page and tab show, the tour's
//! rows, and refreshing the shown page.

use super::*;
use opendj_i18n::{tr, tr_str};

impl Prefs {
    /// A page was opened or the search changed.
    pub(super) fn shown(&mut self) {
        if let Some(app) = self.app.upgrade() {
            // The devices as last scanned: no driver is loaded for this.
            app.global::<AudioSettings>().invoke_refresh();
            // Devices plugged in since show up: Windows Audio's are looked
            // at again, on a thread of its own, and the rows follow (see
            // `poll`). ASIO drivers are left alone until Refresh devices:
            // loading them takes seconds and can interrupt the sound.
            let g = app.global::<Preferences>();
            if g.get_open() && g.get_page() == AUDIO_PAGE {
                opendj_engine::rescan_devices(DeviceScan::System);
            }
        }
        self.refresh_pending = false;
        self.storage_pending = None;
        self.storage_note.clear();
        self.sources_note.clear();
        self.shortcut_note.clear();
        self.refresh();
    }

    /// Fills the rows again for what is shown.
    pub(super) fn refresh(&mut self) {
        let Some(app) = self.app.upgrade() else {
            return;
        };
        let g = app.global::<Preferences>();
        let query = g.get_query().to_lowercase();
        let pages = g.get_pages();
        let searching = !query.trim().is_empty();
        let tabs = if searching {
            Vec::new()
        } else {
            self.tabs(g.get_page())
        };
        let tab = (g.get_tab().max(0) as usize).min(tabs.len().saturating_sub(1));
        g.set_tab(tab as i32);
        g.set_tabs(strings(&tabs));
        let items: Vec<PrefItem> = if !searching {
            let mut items = self.page(&app, g.get_page(), tab);
            into_cards(&mut items);
            items
        } else {
            let words: Vec<&str> = query.split_whitespace().collect();
            (0..PARTS)
                .filter(|&p| part_offered(p))
                .flat_map(|p| {
                    let name =
                        slint::Model::row_data(&pages, page_of(p) as usize).unwrap_or_default();
                    self.part(&app, p, None).into_iter().map(move |mut item| {
                        item.page_name = name.to_uppercase().into();
                        item
                    })
                })
                .filter(|item| item.kind != NOTE && item.kind != HEADING && !item.title.is_empty())
                .filter(|item| {
                    // In another language, the English name of a setting
                    // (as a guide or a video says it) finds it too.
                    let english = |shown: &str| opendj_i18n::english(shown).unwrap_or_default();
                    let text = format!(
                        "{} {} {} {} {}",
                        item.title,
                        item.detail,
                        item.page_name,
                        english(&item.title),
                        english(&item.detail)
                    )
                    .to_lowercase();
                    words.iter().all(|w| text.contains(w))
                })
                .collect()
        };
        let view = (!searching).then_some((g.get_page(), tab));
        // On the plugin list, typing in its search box fills the rows
        // again: change them in place so the box isn't made anew.
        let in_place =
            view.is_some() && view == self.filled && matches!(view, Some((PLUGINS_PAGE, 1 | 2)));
        if !in_place || !patch_rows(&g.get_items(), &items) {
            g.set_items(ModelRc::new(VecModel::from(items)));
        }
        {
            let p = self.audio_plugins.borrow();
            g.set_plugins_found(!p.effects().is_empty() || !p.instruments().is_empty());
        }
        self.filled = view;
        show_wizard(&app, self.wizard.as_ref());
        self.generation += 1;
    }

    /// The rows of a part of the tour's setup dialog: the settings it asks
    /// about, as on their pages. `heard` says what the controller check
    /// last heard ("" for nothing yet).
    pub fn tour_items(&mut self, part: Part, heard: &str) -> Vec<PrefItem> {
        let Some(app) = self.app.upgrade() else {
            return Vec::new();
        };
        match part {
            Part::Audio => {
                let mut items: Vec<PrefItem> = self
                    .part(&app, AUDIO, None)
                    .into_iter()
                    .filter(|i| i.id == "outputs" || i.id == "levels")
                    .collect();
                items.push(PrefItem {
                    action: tr!("Play").into(),
                    ..item(
                        "tour_tone:1",
                        BUTTON,
                        &tr!("Test the speakers"),
                        &tr!("A short beep in the master."),
                    )
                });
                items.push(PrefItem {
                    action: tr!("Play").into(),
                    ..item(
                        "tour_tone:2",
                        BUTTON,
                        &tr!("Test the headphones"),
                        &tr!("A short beep in the headphones."),
                    )
                });
                items.push(item(
                    "",
                    NOTE,
                    "",
                    &tr!(
                        "Controller with a sound card, such as the DDJ-FLX4: pick it for both, on \
                     channels 1 & 2 and 3 & 4."
                    ),
                ));
                items
            }
            Part::Controller => {
                let mut items = vec![item(
                    "",
                    NOTE,
                    "",
                    if heard.is_empty() {
                        tr_str!("Press a button or move a knob to check it's working.")
                    } else {
                        heard
                    },
                )];
                items.extend(self.controller_items());
                items
            }
            Part::Library => {
                let mut items = self.music_folder_items();
                items.push(item("", HEADING, &tr!("Import"), ""));
                let mut found = false;
                let importers = crate::stores::importers();
                for i in &importers {
                    if settings::import_database(i.as_ref()).is_none() {
                        continue;
                    }
                    found = true;
                    let title = i.title();
                    if settings::import_enabled(i.id()) {
                        items.push(item(
                            "",
                            NOTE,
                            &tr!("Importing from {}", title),
                            &tr!("Kept up to date."),
                        ));
                    } else {
                        items.push(PrefItem {
                            action: tr!("Set up…").into(),
                            ..item(
                                &format!("import_start:{}", i.id()),
                                BUTTON,
                                &tr!("Import from {}", title),
                                &tr!("Tracks, cues, grids and lists."),
                            )
                        });
                    }
                }
                for app_name in crate::tour::other_dj_apps() {
                    if importers.iter().any(|i| i.title() == app_name) {
                        continue;
                    }
                    found = true;
                    items.push(PrefItem {
                        value: tr!("Coming soon").into(),
                        ..item(
                            "",
                            BUTTON,
                            &tr!("Import from {}", app_name),
                            &tr!("Found on this computer."),
                        )
                    });
                }
                if !found {
                    items.push(item(
                        "",
                        NOTE,
                        "",
                        &tr!("No other DJ app found. Settings › Library › Import has them later."),
                    ));
                }
                if !self.library_note.is_empty() {
                    items.push(item("", NOTE, "", &self.library_note));
                }
                // Usage stats are on from the start, so the first run says so
                // with the switch at hand (Settings › Privacy has it too).
                if crate::usage::allowed() {
                    items.push(item("", HEADING, &tr!("Privacy"), ""));
                    items.extend(
                        self.privacy_items()
                            .into_iter()
                            .filter(|i| i.id == crate::usage::KEY),
                    );
                }
                items
            }
            Part::Mixing => Vec::new(),
        }
    }

    /// A page's rows on its tab `tab`: those of each part the tab shows.
    pub(super) fn page(&mut self, app: &AppWindow, page: i32, tab: usize) -> Vec<PrefItem> {
        let mut items = Vec::new();
        for (part, t) in page_tabs(page)
            .into_iter()
            .nth(tab)
            .map(|(_, parts)| parts)
            .unwrap_or_default()
        {
            items.extend(self.part(app, part, Some(t)));
        }
        items
    }

    /// A part's rows: of one of its tabs, or of all of them for a search
    /// (`tab` None).
    pub(super) fn part(&mut self, app: &AppWindow, page: i32, tab: Option<usize>) -> Vec<PrefItem> {
        // `tab` None is every tab, for a search.
        let shows = |t: usize| tab.is_none_or(|x| x == t);
        match page {
            AUDIO => {
                let mut items = Vec::new();
                if shows(0) {
                    // Sample rate and buffer feed the tour's outputs table
                    // too; on this page they have rows of their own.
                    let rate = self.sample_rate_item();
                    let buffer = self.buffer_item();
                    let g = app.global::<AudioSettings>();
                    g.set_rates(rate.choices.clone());
                    g.set_rate(rate.chosen);
                    g.set_buffers(buffer.choices.clone());
                    g.set_buffer(buffer.chosen);
                    items.push(mixer_mode_item());
                    // With an external mixer the outputs are fixed rows.
                    let external = settings::audio_setup().external_mixer;
                    items.extend([
                        PrefItem {
                            value: if external { "" } else { "add-output" }.into(),
                            ..item("", HEADING, &tr!("Outputs"), "")
                        },
                        item("outputs", OUTPUTS, "", ""),
                    ]);
                    items.extend(deck_output_items());
                    items.extend([
                        PrefItem {
                            value: "add-input".into(),
                            ..item("inputs", HEADING, &tr!("Inputs"), "")
                        },
                        self.inputs_item(),
                        item("", HEADING, &tr!("Timing"), ""),
                        rate,
                        buffer,
                        item("", NOTE, "", &self.audio_health()),
                        self.refresh_devices_item(),
                    ]);
                }
                if shows(1) {
                    items.extend([
                        record_source_item(),
                        {
                            let r = settings::recording();
                            PrefItem {
                                choices: strings(&RECORD_FORMATS.map(|f| f.2)),
                                chosen: RECORD_FORMATS
                                    .iter()
                                    .position(|f| (f.0, f.1) == (r.format, r.bits))
                                    .unwrap_or(0) as i32,
                                ..item(
                                    "recording_format",
                                    MENU,
                                    &tr!("Format"),
                                    &tr!("FLAC is lossless and about half the size of WAV."),
                                )
                            }
                        },
                        air_ceiling_item(),
                    ]);
                }
                if shows(2) {
                    items.push(item(
                        "room_eq",
                        ROOM_EQ,
                        &tr!("Room EQ"),
                        &tr!("Corrects the room the main output or the booth plays into."),
                    ));
                }
                items
            }
            CONTROLLERS => {
                let mut items = Vec::new();
                if shows(0) {
                    items.extend(self.controller_items());
                }
                if shows(1) {
                    items.extend(crate::midi_clock::items());
                }
                if shows(2) {
                    items.extend(osc_items());
                }
                items
            }
            VINYL => self.vinyl_items(),
            LIBRARY => self.library_page(tab),
            ANALYSIS => {
                let (lo, hi) = bpm_range();
                let names: Vec<String> = BPM_RANGES
                    .iter()
                    .map(|&(a, b)| {
                        let default = (a, b) == analysis::DEFAULT_BPM_RANGE;
                        format!("{a} – {b} BPM{}", if default { " (default)" } else { "" })
                    })
                    .collect();
                let chosen = BPM_RANGES.iter().position(|&r| r == (lo, hi)).unwrap_or(1);
                vec![
                    PrefItem {
                        choices: strings(&names),
                        chosen: chosen as i32,
                        ..item(
                            "bpm_range",
                            MENU,
                            &tr!("BPM range"),
                            &tr!("Where tempos are looked for in newly analysed tracks. \
                             A track tagged with a genre known for its tempo, like \
                             drum & bass or hip-hop, is read at that genre's tempo instead."),
                        )
                    },
                    PrefItem {
                        choices: strings(&[tr!("Standard"), tr!("Beat This!")]),
                        chosen: i32::from(settings::flag("neural_beats", true)),
                        ..item(
                            "beat_detector",
                            SEGMENTED,
                            &tr!("Beat detection"),
                            &tr!(
                                "Beat This! (an open-source neural network) finds downbeats, \
                             so bar 1 starts on one. \
                             It takes a few seconds more per track, after the waveform. \
                             Edited and imported grids stay."
                            ),
                        )
                    },
                    PrefItem {
                        choices: strings(&[tr!("Fixed"), tr!("Auto"), tr!("Flexible")]),
                        chosen: GridMode::ALL
                            .iter()
                            .position(|&m| m == grid_mode())
                            .unwrap_or(1) as i32,
                        ..item(
                            "grid_mode",
                            SEGMENTED,
                            &tr!("Grids"),
                            &tr!(
                                "How grids follow the tempo. Auto keeps one tempo unless the \
                             track drifts for a while. Fixed always keeps one. Flexible \
                             follows the beats bar by bar, for live drums. \
                             A track can have its own in Edit Grid or its right-click menu. \
                             Edited and locked grids stay."
                            ),
                        )
                    },
                    PrefItem {
                        choices: strings(&[tr!("Standard"), tr!("Neural"), tr!("Compact")]),
                        chosen: key_detector().id() as i32,
                        ..item(
                            "key_detector",
                            SEGMENTED,
                            &tr!("Key detection"),
                            &tr!(
                                "Compact, the default, is a small network: about as accurate \
                             as Neural at a third of its time. Standard needs no network. \
                             Keys from tags stay."
                            ),
                        )
                    },
                    PrefItem {
                        choices: strings(&[tr!("Off"), tr!("Fixed"), tr!("My library")]),
                        chosen: match settings::energy_scale() {
                            None => 0,
                            Some(opendj_library::set_stage::EnergyScale::Fixed) => 1,
                            Some(opendj_library::set_stage::EnergyScale::Library) => 2,
                        },
                        ..item(
                            settings::ENERGY_SCALE,
                            SEGMENTED,
                            &tr!("Energy"),
                            &tr!(
                                "Energy 1-10 and Set Stage columns. Fixed rates every track \
                             on the same scale, set on dance music. My library spreads \
                             your own tracks from 1 to 10. Off measures nothing. \
                             Estimated cost: 1-2 min more analysis per 1,000 tracks; \
                             turning it on re-reads tracks already analysed in the \
                             background, about 4-5 min per 1,000."
                            ),
                        )
                    },
                ]
                .into_iter()
                .chain(self.analysis_cache.items())
                .chain(self.stems_items())
                .collect()
            }
            DECKS => {
                let range = settings::number("rate_range", DEFAULT_RATE_RANGE);
                let names: Vec<String> = RATE_RANGES
                    .iter()
                    .map(|r| format!("{}%", (r * 100.0).round()))
                    .collect();
                let cue = settings::number("cue_mode", CUE_MODES[0]);
                let hotcue = settings::number("hotcue_mode", HOTCUE_MODES[1]);
                let mut items = Vec::new();
                if shows(0) {
                    items.extend([
                        PrefItem {
                            choices: strings(&[tr!("Hold to preview"), tr!("Set and return")]),
                            chosen: CUE_MODES.iter().position(|&m| m == cue).unwrap_or(0) as i32,
                            action: "pics:cue".into(),
                ..item(
                                "cue_mode",
                                SEGMENTED,
                                &tr!("CUE button"),
                                &tr!("Hold to preview plays while CUE is held, as on club players."),
                            )
                        },
                        PrefItem {
                            choices: strings(&[tr!("Hold to preview"), tr!("Tap to play")]),
                            chosen: HOTCUE_MODES.iter().position(|&m| m == hotcue).unwrap_or(1) as i32,
                            ..item(
                                "hotcue_mode",
                                SEGMENTED,
                                &tr!("Paused hot cues"),
                                &tr!("Hold to preview plays from the hot cue while you hold the pad, then goes \
                                 back and stops; press PLAY while holding to keep it playing. Tap to play \
                                 plays from the hot cue and keeps playing. A playing deck always jumps."),
                            )
                        },
                        PrefItem {
                            choices: strings(&[tr!("Off"), tr!("0.5 s"), tr!("1 s"), tr!("2 s")]),
                            chosen: chosen_time(&BRAKE_TIMES, "brake_time"),
                            ..item(
                                "brake_time",
                                SEGMENTED,
                                &tr!("PLAY brake"),
                                &tr!("PLAY slows the deck to a stop over this time, its pitch falling like a \
                                 turntable switched off. CUE, hot cues and jumps still stop at once."),
                            )
                        },
                        PrefItem {
                            choices: strings(&[tr!("Off"), tr!("0.25 s"), tr!("0.5 s"), tr!("1 s")]),
                            chosen: chosen_time(&SPINUP_TIMES, "spinup_time"),
                            ..item(
                                "spinup_time",
                                SEGMENTED,
                                &tr!("PLAY spin-up"),
                                &tr!("PLAY brings a stopped deck up to speed over this time, as a turntable \
                                 does. A synced deck starts at full speed to stay on the beat."),
                            )
                        },
                        switch(
                            "quantize",
                            &tr!("Quantize"),
                            &tr!("Decks start with quantize on: cues, loops, play and jumps land on the beat. \
                             Right-click a deck's SYNC to switch it for that deck."),
                            settings::flag("quantize", true),
                        ),
                        switch(
                            "vinyl_mode",
                            &tr!("Vinyl mode"),
                            &tr!("Touching the top of a controller's jog grabs the record to scratch. \
                             Off, the top bends the tempo like the rim, as CDJ mode does."),
                            settings::flag("vinyl_mode", true),
                        ),
                        switch(
                            "protect_playing",
                            &tr!("Protect playing decks"),
                            &tr!("A track can't be loaded onto a deck while it plays."),
                            settings::flag("protect_playing", true),
                        ),
                        switch(
                            "pfl_on_load",
                            &tr!("Headphones follow the loaded deck"),
                            &tr!("Loading a track cues its deck in the headphones and takes the other decks out of the cue. What the room hears doesn't change, and automix leaves the cue alone."),
                            settings::flag("pfl_on_load", true),
                        ),
                        item("auto_reset", HEADING, &tr!("Auto reset on load"), ""),
                    ]);
                    items.extend(AUTO_RESETS.map(|(id, title, detail)| {
                        switch(
                            id,
                            &opendj_i18n::translate(title),
                            &opendj_i18n::translate(detail),
                            settings::flag(id, true),
                        )
                    }));
                    items.push(PrefItem {
                        choices: strings(&[tr!("Reset"), tr!("Follow")]),
                        chosen: settings::flag("auto_reset_follow", true) as i32,
                        ..item(
                            "auto_reset_follow",
                            SEGMENTED,
                            &tr!("Controller Mode"),
                            &tr!("What a reset does to gain, EQ, filter and tempo when your controller has a knob or fader for them. Follow takes the knob's position, so it works at once. Reset goes back to normal on screen, and the knob waits until you turn it through that point."),
                        )
                    });
                }
                if shows(1) {
                    let camelot = app.global::<KeyNotation>().get_camelot();
                    items.extend([
                        PrefItem {
                            choices: strings(&names),
                            chosen: RATE_RANGES
                                .iter()
                                .position(|&r| (r - range).abs() < 1e-6)
                                .unwrap_or(2) as i32,
                            ..item(
                                "rate_range",
                                MENU,
                                &tr!("Tempo fader range"),
                                &tr!("How far the tempo fader changes the speed, either way."),
                            )
                        },
                        PrefItem {
                            choices: strings(&[tr!("Up slows down"), tr!("Up speeds up")]),
                            chosen: if settings::flag("tempo_up_faster", false) { 1 } else { 0 },
                            ..item(
                                "tempo_direction",
                                SEGMENTED,
                                &tr!("Tempo fader direction"),
                                &tr!("Which way the tempo faders, on screen and on controllers, speed \
                                 the deck up. Club players slow down as the fader goes up."),
                            )
                        },
                        switch(
                            "keylock_default",
                            &tr!("Key lock on at start"),
                            &tr!("Tempo changes keep the key. Right-click a deck's tempo fader to switch it; its line turns lilac while on."),
                            settings::flag("keylock_default", true),
                        ),
                        PrefItem {
                            choices: strings(&[
                                tr!("Camelot · 8A"),
                                tr!("Open Key · 1m"),
                                tr!("Sharps · A#m"),
                                tr!("Flats · Bbm"),
                            ]),
                            chosen: match (camelot, key::notation()) {
                                (true, key::Notation::OpenKey) => 1,
                                (true, _) => 0,
                                (false, key::Notation::Flats) => 3,
                                (false, _) => 2,
                            },
                            ..item(
                                "key_notation",
                                MENU,
                                &tr!("Key notation"),
                                &tr!("How keys are written on the decks and in the track list. \
                                 Clicking a deck's key switches between the wheel and notes. \
                                 Keys in your files' tags stay as they are."),
                            )
                        },
                        PrefItem {
                            choices: strings(&[tr!("Harmonic · 4 keys"), tr!("Fuzzy · 6 keys")]),
                            chosen: key_mixing().id() as i32,
                            ..item(
                                "key_mixing",
                                SEGMENTED,
                                &tr!("Key mixing"),
                                &tr!("Which keys the track list marks in lilac as mixing with the track \
                                 playing. Harmonic: the same number, or the next one with the same \
                                 letter (8A: 8A, 8B, 7A, 9A). Fuzzy ignores the letter, so 7B and 9B \
                                 mix too."),
                            )
                        },
                        PrefItem {
                            choices: strings(&[tr!("Off"), tr!("±1 semitone"), tr!("±2 semitones")]),
                            chosen: key_match_range() as i32,
                            ..item(
                                "key_match_on_load",
                                SEGMENTED,
                                &tr!("Match key on load"),
                                &tr!("A track loaded while another deck plays is shifted up or down to \
                                 mix with it, with key lock on. The track list marks those tracks with \
                                 the shift they'd get."),
                            )
                        },
                        switch(
                            "bpm_match_on_load",
                            &tr!("Match tempo on load"),
                            &tr!("A track loaded while another deck plays takes its tempo (or half or double it), without syncing."),
                            settings::flag("bpm_match_on_load", false),
                        ),
                        switch(
                            "sync_on_play",
                            &tr!("Sync on play"),
                            &tr!("Pressing PLAY on a deck that isn't synced lines its beats up with the other deck once."),
                            settings::flag("sync_on_play", false),
                        ),
                    ]);
                }
                if shows(2) {
                    items.extend([
                        PrefItem {
                            choices: strings(&[tr!("Off"), tr!("Beats"), tr!("Beats and phrases")]),
                            chosen: beat_counter_mode(),
                            ..item(
                                "beat_counter",
                                SEGMENTED,
                                &tr!("Beat counter"),
                                &tr!("Squares in each deck header light up beat by beat, the first of \
                                 the bar brighter, with the bars of the phrase under them. With \
                                 phrases, the header also counts down the bars to the next phrase \
                                 and names it."),
                            )
                        },
                        switch(
                            "phase_meter",
                            &tr!("Phase meter"),
                            &tr!("In 2-Deck, a line under each overview shows how early or late the \
                             deck's beats land against the master deck's, with arrows for which \
                             way to move the tempo fader."),
                            settings::flag("phase_meter", false),
                        ),
                        PrefItem {
                            choices: choices(&crate::track_end::LABELS),
                            chosen: crate::track_end::chosen() as i32,
                            ..item(
                                crate::track_end::KEY,
                                MENU,
                                &tr!("Track end warning"),
                                &tr!("A playing deck's remaining time blinks red this long before the \
                                 track ends. Not while a loop plays."),
                            )
                        },
                        PrefItem {
                            choices: choices(&crate::track_end::STYLE_LABELS),
                            chosen: crate::track_end::style() as i32,
                            ..item(
                                crate::track_end::STYLE_KEY,
                                SEGMENTED,
                                &tr!("Warning type"),
                                &tr!("What blinks near the track's end: the remaining time in red, the \
                                 ring round the deck's jog in its color, or both."),
                            )
                        },
                    ]);
                }
                if shows(3) {
                    let on = crate::browser::smart_cues_chosen().is_some();
                    items.push(switch(
                        "smart_cues",
                        &tr!("On every track"),
                        &tr!(
                            "Every track gets Smart cues when it loads: hot cues placed from its \
                             phrases (Start, Intro end, All in, Build, Drop, Break, Drop 2 and \
                             Outro), always on the same pads. Your own cues stay. Smart cues \
                             aren't saved until you change one."
                        ),
                        on,
                    ));
                    // The bank, count and hide choices also place the set a
                    // deck's button shows, so they show with the switch off.
                    {
                        items.extend([
                            PrefItem {
                                choices: strings(&[tr!("Bank A"), tr!("Bank B")]),
                                chosen: settings::number("smart_cues_bank", 1.0).clamp(0.0, 1.0)
                                    as i32,
                                ..item(
                                    "smart_cues_bank",
                                    SEGMENTED,
                                    &tr!("Bank"),
                                    &tr!(
                                        "Bank B keeps pads 1-8 for your own cues. A pad with your \
                                     own cue keeps it, unless Hide own cues is on."
                                    ),
                                )
                            },
                            PrefItem {
                                choices: strings(&["1", "2", "3", "4", "5", "6", "7", "8"]),
                                chosen: settings::number("smart_cues_count", 8.0).clamp(1.0, 8.0)
                                    as i32
                                    - 1,
                                ..item(
                                    "smart_cues_count",
                                    MENU,
                                    &tr!("Number of cues"),
                                    &tr!("How many of the eight to place, from Start on."),
                                )
                            },
                            switch(
                                "smart_cues_hide",
                                &tr!("Hide own cues"),
                                &tr!(
                                    "Smart cues take every pad of their bank. Your own cues there \
                                 come back when the Smart cues are taken off, and become memory \
                                 cues if you keep the Smart cues."
                                ),
                                settings::flag("smart_cues_hide", false),
                            ),
                        ]);
                    }
                }
                items
            }
            MIXER => self.mixer_general(),
            SOURCES => self.sources_page(tab.is_none()),
            INSTRUMENTS => self.instruments_page(tab.is_none()),
            AUDIO_PLUGINS => self.audio_plugin_page(tab),
            BROADCAST => {
                let mut items = Vec::new();
                if shows(0) {
                    items.extend(self.broadcast_page());
                    items.extend([
                        item("loudness", HEADING, &tr!("Loudness"), ""),
                        loudness_target_item(),
                    ]);
                }
                if shows(1) {
                    items.extend(self.now_playing_page());
                }
                items
            }
            PRIVACY => self.privacy_items(),
            PLAYER => {
                let mut items = scrobble_items();
                items.extend(lastfm_items());
                items
            }
            MEDIA_KEYS => keyboard::media_key_items(),
            KEYBOARD => self.keyboard_page(),
            LAYOUTS => {
                use crate::wave_look as wl;
                let mut items = Vec::new();
                if shows(0) {
                    items.extend([
                        PrefItem {
                            choices: strings(&wl::COLOR_LABELS),
                            chosen: wl::color() as i32,
                            action: "pics:wave".into(),
                            ..item(
                                wl::COLOR_KEY,
                                SEGMENTED,
                                &tr!("Style"),
                                &tr!("How the deck waveforms are colored. The colors of each \
                                 style are picked in the waveform menu."),
                            )
                        },
                        PrefItem {
                            choices: strings(&wl::SHAPE_LABELS),
                            chosen: wl::half() as i32,
                            ..item(
                                wl::HALF_KEY,
                                SEGMENTED,
                                &tr!("Size"),
                                &tr!("Half draws the waveforms from the bottom up."),
                            )
                        },
                        PrefItem {
                            choices: strings(&[
                                opendj_i18n::tr_in!("needle", "Center"),
                                tr!("Left"),
                            ]),
                            chosen: wl::needle_left() as i32,
                            ..item(
                                wl::NEEDLE_KEY,
                                SEGMENTED,
                                &tr!("Needle"),
                                &tr!("Where the play line sits in the large waveforms. Left \
                                 shows more of what is coming."),
                            )
                        },
                        switch(
                            crate::wave_look::GAIN_KEY,
                            &tr!("Size follows gain"),
                            &tr!("A deck's gain knob makes its large waveform taller or shorter."),
                            settings::flag(crate::wave_look::GAIN_KEY, true),
                        ),
                    ]);
                    {
                        use crate::wave_lead_in as li;
                        items.push(PrefItem {
                            choices: strings(
                                &li::LABELS.map(|l| opendj_i18n::translate_here("lead-in", l)),
                            ),
                            chosen: li::choice() as i32,
                            ..item(
                                li::KEY,
                                SEGMENTED,
                                &tr!("Grid before first beat"),
                                &tr!("How the large waveforms draw the beat and bar lines \
                                     before the first beat of a track that opens with a quiet \
                                     intro. Dimmed shows where the beat starts and keeps the \
                                     bars for setting cues in the intro. Other tracks, and a \
                                     grid being edited, always draw every line."),
                            )
                        });
                    }
                    {
                        use crate::wave_quality as wq;
                        items.push(PrefItem {
                            choices: strings(
                                &wq::LABELS.map(|l| opendj_i18n::translate_here("quality", l)),
                            ),
                            chosen: wq::choice() as i32,
                            ..item(
                                wq::KEY,
                                SEGMENTED,
                                &tr!("Quality"),
                                &tr!(
                                    "Low draws less, for computers that stutter: no close-up \
                                     wave or white attacks, the large waveforms at standard \
                                     resolution and at most 60 frames a second. Auto switches \
                                     to Low when frames come too slowly while a deck first \
                                     plays. {}",
                                    wq::auto_note()
                                ),
                            )
                        });
                    }
                }
                if shows(1) {
                    let on = app.global::<crate::WaveLook>().get_phrases() > 0;
                    items.push(switch(
                        wl::PHRASES_ON_KEY,
                        &tr!("Phrases"),
                        &tr!(
                            "Shows the phrases (intro, build, drop and so on) as a bar under \
                         each overview and as flags on the large waveforms. The same \
                         switch as PHRASES in the waveform menu."
                        ),
                        on,
                    ));
                    if on {
                        items.push(PrefItem {
                            choices: choices(&wl::PHRASE_LABELS),
                            chosen: wl::phrase_label() as i32,
                            ..item(
                                wl::PHRASE_LABELS_KEY,
                                SEGMENTED,
                                &tr!("Phrase labels"),
                                &tr!("What each block of the 2-Deck phrase bar says: its type, \
                                 its length in bars, or both. The flags on the large \
                                 waveforms always name the next phrase."),
                            )
                        });
                    }
                }
                if shows(THEME_TAB) {
                    items.extend([PrefItem {
                        choices: strings(
                            &crate::appearance::LABELS
                                .map(|l| opendj_i18n::translate_here("theme", l)),
                        ),
                        chosen: crate::appearance::mode() as i32,
                        ..item(
                            crate::appearance::KEY,
                            SEGMENTED,
                            &tr!("Appearance"),
                            &tr!(
                                "Light is easier to read in daylight and at outdoor gigs; the \
                                 waveforms stay on black in both. Match system follows your \
                                 computer's light or dark setting."
                            ),
                        )
                    }]);
                    items.push(item(
                        crate::appearance::ACCENT_KEY,
                        ACCENT,
                        &tr!("Accent color"),
                        &tr!(
                            "The color of lit buttons, selected rows and highlights, in Dark \
                         and Light. Skin's accent uses the color the skin in use comes \
                         with; + picks any color, and the last one you picked stays in \
                         the row."
                        ),
                    ));
                    items.extend([PrefItem {
                        choices: strings(&crate::ui_scale::LABELS),
                        chosen: crate::ui_scale::step() as i32,
                        ..item(
                            crate::ui_scale::KEY,
                            SEGMENTED,
                            &tr!("Interface scale"),
                            &tr!(
                                "Makes everything smaller to fit a small screen, or larger to \
                             read from further away. A step too large for this screen \
                             uses the largest that fits."
                            ),
                        )
                    }]);
                    items.push(PrefItem {
                        choices: strings(&crate::language::labels()),
                        chosen: crate::language::chosen() as i32,
                        ..item(
                            crate::language::KEY,
                            MENU,
                            &opendj_i18n::tr!("Language"),
                            &opendj_i18n::tr!(
                                "The language of the interface. Match system follows your \
                                 computer's language. Text with no translation yet shows \
                                 in English."
                            ),
                        )
                    });
                    items.push(switch(
                        crate::splash::KEY,
                        &tr!("Splash screen"),
                        &tr!(
                            "Shows the openDJ logo, the version and each startup step while \
                         openDJ opens."
                        ),
                        crate::splash::enabled(),
                    ));
                }
                if shows(SKINS_TAB) {
                    items.push(item(
                        "skins",
                        SKINS,
                        &tr!("Skins"),
                        &tr!(
                            "The skin in use and the skins you have. A skin can change colors, \
                         icons, the font, control faces and the layout; Theme's \
                         appearance, accent and scale stay yours."
                        ),
                    ));
                }
                if shows(2) {
                    items.extend([PrefItem {
                        choices: choices(&crate::appearance::BUTTON_LABELS),
                        chosen: crate::appearance::buttons() as i32,
                        ..item(
                            crate::appearance::BUTTONS_KEY,
                            SEGMENTED,
                            &tr!("Buttons"),
                            &tr!(
                                "Flat draws the deck's pads, tabs and bars as plain fills. Raised \
                             lights them from above, with a platter under the jog."
                            ),
                        )
                    }]);
                }
                if shows(3) {
                    items.extend([PrefItem {
                        choices: choices(&crate::list_text::LABELS),
                        chosen: crate::list_text::size() as i32,
                        ..item(
                            crate::list_text::KEY,
                            SEGMENTED,
                            &tr!("List text"),
                            &tr!(
                                "Larger text in the track list, the lists and the side panel, \
                             with taller rows to match."
                            ),
                        )
                    }]);
                    items.extend([
                        PrefItem {
                            choices: strings(&[tr!("Dot"), tr!("Strip"), tr!("Tint"), tr!("Off")]),
                            chosen: settings::track_color().unwrap_or(0) as i32,
                            action: "pics:trackcolor".into(),
                            ..item(
                                "track_color",
                                SEGMENTED,
                                &tr!("Track color"),
                                &tr!("How a track's color shows in the track list."),
                            )
                        },
                        PrefItem {
                            choices: strings(&[tr!("Accent"), tr!("Camelot")]),
                            chosen: i32::from(settings::key_colors()),
                            ..item(
                                "key_colors",
                                SEGMENTED,
                                &tr!("Key color"),
                                &tr!("Accent: keys are white, and while a track plays the keys \
                                 that mix with it light up in your accent color. Camelot: \
                                 every key takes its color from the Camelot wheel, so keys \
                                 that mix sit in neighboring colors; 8A and 8B share one."),
                            )
                        },
                        PrefItem {
                            choices: choices(&crate::waves::STYLES),
                            chosen: crate::waves::style() as i32,
                            ..item(
                                crate::waves::STYLE_KEY,
                                MENU,
                                &tr!("List waveforms"),
                                &tr!("The small waveforms in the track list: shades of lilac, \
                                 or the full color of the deck waveforms (deep red lows, \
                                 amber mids, ice-blue highs)."),
                            )
                        },
                    ]);
                }
                if shows(4) {
                    items.extend(self.karaoke_items());
                }
                items
            }
            _ => Vec::new(),
        }
    }

    /// The tabs a page has; a page with one shows none.
    pub(super) fn tabs(&self, page: i32) -> Vec<String> {
        let tabs = page_tabs(page);
        if tabs.len() < 2 {
            return Vec::new();
        }
        tabs.iter()
            .map(|(name, _)| opendj_i18n::translate_here("tab", name))
            .collect()
    }
}

/// Which of `times` the saved setting `id` is, Off when it is none of them.
fn chosen_time(times: &[f64], id: &str) -> i32 {
    let t = settings::number(id, 0.0);
    times
        .iter()
        .position(|&x| (x - t).abs() < 1e-6)
        .unwrap_or(0) as i32
}
