// Pioneer-DDJ-FLX4-Lite-script.js
// ****************************************************************************
// * openDJ Lite's mapping script for the Pioneer DDJ-FLX4, written for
// * openDJ from the FLX4's MIDI messages (openDJ's controller picture,
// * crates/controllers/layouts/flx4.json) and openDJ's own controls. It
// * shares no code with the full app's FLX4 mapping.
// ****************************************************************************
//
//  The FLX4 sends deck 1 on MIDI channel 1 and deck 2 on channel 2; its pads
//  on channels 8/9 (deck 1, the second with SHIFT held) and 10/11 (deck 2);
//  the Beat FX on channels 5/6 and the rest of the mixer and the browser on
//  channel 7. SHIFT changes the notes the controller sends, so the mapping
//  keeps no SHIFT state of its own. The pad mode buttons change the notes
//  the pads send too: each mode has its own row of eight notes.
//
//  Pads: HOT CUE sets and plays hot cues (SHIFT clears), PAD FX 1 plays
//  loop rolls, BEAT JUMP jumps back and forward 4, 8, 16 and 32 beats,
//  SAMPLER plays the sampler's slots (SHIFT stops them), BEAT LOOP loops
//  1/4 beat up to 32 beats and KEY SHIFT moves the key down and up. The
//  mode buttons open the matching page of pads on screen.
//
//  Not mapped in Lite: KEYBOARD, PAD FX 2, SMART CFX and SMART FADER.

var PioneerDDJFLX4Lite = {};

(function(L) {
    "use strict";

    // Scratch feel: the platter's ticks per turn, the record speed it
    // stands for, and the filter that follows the hand.
    var TICKS_PER_TURN = 720;
    var RPM = 33 + 1 / 3;
    var ALPHA = 1 / 8;
    var BETA = ALPHA / 32;
    // SHIFT + jog searches through the track this much faster.
    var SEARCH_SCALE = 75;
    // Relative jog and browse messages count from 64 (no movement).
    var STILL = 64;

    // The keep-alive the FLX4 waits for from DJ software: without it, it
    // falls back to its demo lights after a while.
    var KEEP_ALIVE = [0xF0, 0x00, 0x40, 0x05, 0x00, 0x00, 0x04, 0x05, 0x00, 0x50, 0x02, 0xF7];

    var BEAT_FX = "[EffectRack1_EffectUnit5]";
    var BEAT_FX_SLOT = "[EffectRack1_EffectUnit5_Effect1]";

    var ON = 0x7F;
    var OFF = 0x00;

    // Loop lengths, in beats, by pad.
    var ROLLS = [1 / 16, 1 / 8, 1 / 4, 1 / 2, 1, 2, 4, 8];
    var LOOPS = [1 / 4, 1 / 2, 1, 2, 4, 8, 16, 32];
    // Beat jump pads go back and forward in pairs, as on screen.
    var JUMPS = [-4, 4, -8, 8, -16, 16, -32, 32];
    // Key shift pads.
    var KEYS = ["pitch_down", "pitch_up", "reset_key", "sync_key",
        "pitch_down_small", "pitch_up_small", null, null];

    // openDJ's pad pages (the deck's `pad_panel`) for each mode button,
    // by the note the button sends.
    var PAGES = {0x1B: 0, 0x1E: 9, 0x20: 2, 0x22: 3, 0x69: 7, 0x6B: 6, 0x6D: 5, 0x6F: 8};

    // Pad notes start at these for each mode.
    var HOT_CUE = 0x00;
    var PAD_FX1 = 0x10;
    var BEAT_JUMP = 0x20;
    var SAMPLER = 0x30;
    var BEAT_LOOP = 0x60;
    var KEY_SHIFT = 0x70;

    var timers = [];
    var connections = [];
    // The 7-bit high half of each 14-bit tempo fader, by deck.
    var tempoHigh = [0, 0];

    var deckOf = function(group) {
        return group === "[Channel2]" ? 2 : 1;
    };
    var groupOf = function(deck) {
        return "[Channel" + deck + "]";
    };
    // Deck notes are on channel 1 or 2, pads on 8 or 10.
    var deckStatus = function(deck) {
        return 0x90 + deck - 1;
    };
    var padStatus = function(deck) {
        return 0x97 + 2 * (deck - 1);
    };
    var light = function(status, note, on) {
        midi.sendShortMsg(status, note, on ? ON : OFF);
    };
    var pressed = function(value) {
        return value > 0;
    };
    var fmt = function(beats) {
        // 0.0625, 0.125 … as openDJ's control names write them.
        return String(beats);
    };

    // ---------------------------------------------------------------- deck

    L.play = function(channel, control, value, status, group) {
        if (pressed(value)) {
            script.toggleControl(group, "play");
        }
    };

    // Held control: on while the button is down.
    L.hold = function(key) {
        return function(channel, control, value, status, group) {
            engine.setValue(group, key, pressed(value) ? 1 : 0);
        };
    };
    L.cue = L.hold("cue_default");
    L.reverseRoll = L.hold("reverseroll");
    L.startStop = L.hold("start_stop");
    L.loopIn = L.hold("loop_in");
    L.loopOut = L.hold("loop_out");

    // Pressed control: a one-off action on each press.
    L.press = function(key) {
        return function(channel, control, value, status, group) {
            if (pressed(value)) {
                script.triggerControl(group, key, 50);
            }
        };
    };
    L.reloop = L.press("reloop_toggle");
    L.loopHalve = L.press("loop_halve");
    L.loopDouble = L.press("loop_double");
    L.fourBeatLoop = L.press("beatloop_4_activate");
    L.jumpBack = L.press("beatjump_32_backward");
    L.jumpForward = L.press("beatjump_32_forward");
    L.load = L.press("LoadSelectedTrack");
    L.eject = L.press("eject");

    L.sync = function(channel, control, value, status, group) {
        if (pressed(value)) {
            script.toggleControl(group, "sync_enabled");
        }
    };
    L.syncLeader = function(channel, control, value, status, group) {
        if (pressed(value)) {
            script.toggleControl(group, "sync_leader");
        }
    };
    L.quantize = function(channel, control, value, status, group) {
        if (pressed(value)) {
            script.toggleControl(group, "quantize");
        }
    };
    L.pfl = function(channel, control, value, status, group) {
        if (pressed(value)) {
            script.toggleControl(group, "pfl");
        }
    };

    // SHIFT + BEAT SYNC steps through the tempo ranges, keeping the tempo.
    var RANGES = [0.06, 0.10, 0.16, 0.25, 0.50, 1.00];
    L.tempoRange = function(channel, control, value, status, group) {
        if (!pressed(value)) {
            return;
        }
        var now = engine.getValue(group, "rateRange");
        var next = RANGES[0];
        for (var i = 0; i < RANGES.length; i++) {
            if (RANGES[i] > now + 1e-9) {
                next = RANGES[i];
                break;
            }
        }
        engine.setValue(group, "rate_range_set", next);
    };

    // The tempo fader: 14 bits, high half first. At the top it sends 0,
    // which is rate +1 (openDJ's tempo direction setting does the rest).
    L.tempoHigh = function(channel, control, value, status, group) {
        tempoHigh[deckOf(group) - 1] = value;
    };
    L.tempoLow = function(channel, control, value, status, group) {
        var full = (tempoHigh[deckOf(group) - 1] << 7) | value;
        engine.setParameter(group, "rate", 1 - full / 16383);
    };

    // ---------------------------------------------------------------- jog

    // Touching the platter's top scratches, when the deck's VINYL setting
    // is on; letting go ramps the deck back to its speed.
    L.jogTouch = function(channel, control, value, status, group) {
        var deck = deckOf(group);
        if (pressed(value) && engine.getValue(group, "vinyl_mode") > 0) {
            engine.scratchEnable(deck, TICKS_PER_TURN, RPM, ALPHA, BETA);
        } else if (!pressed(value)) {
            engine.scratchDisable(deck, true);
        }
    };

    // The platter's top while touched: scratch; otherwise bend.
    L.jogTop = function(channel, control, value, status, group) {
        var deck = deckOf(group);
        if (engine.isScratching(deck)) {
            engine.scratchTick(deck, value - STILL);
        } else {
            engine.setValue(group, "jog_bend", value - STILL);
        }
    };

    // The rim (and the top with VINYL off) only ever bends.
    L.jogBend = function(channel, control, value, status, group) {
        engine.setValue(group, "jog_bend", value - STILL);
    };

    // SHIFT + jog searches.
    L.jogSearch = function(channel, control, value, status, group) {
        engine.setValue(group, "jog_search", (value - STILL) * SEARCH_SCALE);
    };

    // ---------------------------------------------------------------- pads

    var padIndex = function(control, first) {
        return control - first;
    };

    L.padMode = function(channel, control, value, status, group) {
        if (!pressed(value) || !(control in PAGES)) {
            return;
        }
        engine.setValue(group, "pad_panel", PAGES[control]);
        // pad_panel acts on a change: clear it so the same mode opens its
        // page again next time.
        engine.beginTimer(150, function() {
            engine.setValue(group, "pad_panel", -1);
        }, true);
    };

    L.hotCue = function(channel, control, value, status, group) {
        var n = padIndex(control, HOT_CUE) + 1;
        engine.setValue(group, "hotcue_" + n + "_activate", pressed(value) ? 1 : 0);
    };
    L.hotCueClear = function(channel, control, value, status, group) {
        if (pressed(value)) {
            script.triggerControl(group, "hotcue_" + (padIndex(control, HOT_CUE) + 1) + "_clear", 50);
        }
    };

    L.roll = function(channel, control, value, status, group) {
        var beats = ROLLS[padIndex(control, PAD_FX1)];
        engine.setValue(group, "beatlooproll_" + fmt(beats) + "_activate", pressed(value) ? 1 : 0);
    };

    L.beatJump = function(channel, control, value, status, group) {
        if (!pressed(value)) {
            return;
        }
        var beats = JUMPS[padIndex(control, BEAT_JUMP)];
        var key = "beatjump_" + Math.abs(beats) + (beats < 0 ? "_backward" : "_forward");
        script.triggerControl(group, key, 50);
    };

    var samplerGroup = function(control) {
        return "[Sampler" + (padIndex(control, SAMPLER) + 1) + "]";
    };
    L.sampler = function(channel, control, value, status) {
        if (pressed(value)) {
            script.triggerControl(samplerGroup(control), "cue_gotoandplay", 50);
        }
    };
    L.samplerStop = function(channel, control, value, status) {
        if (pressed(value)) {
            engine.setValue(samplerGroup(control), "play", 0);
        }
    };

    L.beatLoop = function(channel, control, value, status, group) {
        if (!pressed(value)) {
            return;
        }
        var beats = LOOPS[padIndex(control, BEAT_LOOP)];
        var on = engine.getValue(group, "loop_enabled") > 0;
        if (on && Math.abs(engine.getValue(group, "beatloop_size") - beats) < 1e-9) {
            // The loop playing: leave it.
            script.triggerControl(group, "reloop_toggle", 50);
        } else {
            script.triggerControl(group, "beatloop_" + fmt(beats) + "_activate", 50);
        }
    };

    L.keyShift = function(channel, control, value, status, group) {
        var key = KEYS[padIndex(control, KEY_SHIFT)];
        if (key && pressed(value)) {
            script.triggerControl(group, key, 50);
        }
    };

    // ---------------------------------------------------------------- browser

    L.browse = function(channel, control, value) {
        // 1, 2 … clockwise; 127, 126 … the other way.
        var steps = value > STILL ? value - 128 : value;
        engine.setValue("[Library]", "MoveVertical", steps);
    };
    L.browsePress = function(channel, control, value) {
        if (pressed(value)) {
            script.triggerControl("[Library]", "MoveFocusForward", 50);
        }
    };
    L.browseShiftPress = function(channel, control, value) {
        if (pressed(value)) {
            script.triggerControl("[Library]", "MoveFocusBackward", 50);
        }
    };

    // ---------------------------------------------------------------- beat FX

    // CH SELECT: each position sends the state of both deck notes (0x10 on
    // channel 5 for deck 1, 0x11 on channel 6 for deck 2): CH1 is on/off,
    // CH2 is off/on and CH1&CH2 is on/on. Both are tracked, so the second of
    // a CH1&CH2 pair doesn't overwrite the first. Neither on is a move still
    // under way and changes nothing.
    var DECKS = {0x10: 1, 0x11: 2};
    var ROUTE_TARGETS = {1: "[Channel1]", 2: "[Channel2]", 6: "[Master]"};
    var fxDeckOn = {1: false, 2: false};
    L.fxChannel = function(channel, control, value) {
        if (!(control in DECKS)) {
            return;
        }
        fxDeckOn[DECKS[control]] = value > 0;
        var route;
        if (fxDeckOn[1] && fxDeckOn[2]) {
            route = 5;
        } else if (fxDeckOn[1]) {
            route = 1;
        } else if (fxDeckOn[2]) {
            route = 2;
        } else {
            return;
        }
        engine.setValue(BEAT_FX, "route", route);
        for (var r in ROUTE_TARGETS) {
            var on = Number(r) === route || (route === 5 && Number(r) <= 2);
            engine.setValue(BEAT_FX, "group_" + ROUTE_TARGETS[r] + "_enable", on ? 1 : 0);
        }
    };

    L.fxOnOff = function(channel, control, value) {
        if (!pressed(value)) {
            return;
        }
        var on = engine.getValue(BEAT_FX_SLOT, "enabled") > 0 ? 0 : 1;
        engine.setValue(BEAT_FX_SLOT, "enabled", on);
        if (on) {
            engine.setValue(BEAT_FX, "enabled", 1);
        }
    };
    L.fxOff = function(channel, control, value) {
        if (pressed(value)) {
            engine.setValue(BEAT_FX_SLOT, "enabled", 0);
        }
    };
    L.fxNext = function(channel, control, value) {
        if (pressed(value)) {
            script.triggerControl(BEAT_FX_SLOT, "next_effect", 50);
        }
    };
    L.fxPrevious = function(channel, control, value) {
        if (pressed(value)) {
            script.triggerControl(BEAT_FX_SLOT, "prev_effect", 50);
        }
    };
    L.fxShorter = function(channel, control, value) {
        if (pressed(value)) {
            script.triggerControl(BEAT_FX_SLOT, "beats_halve", 50);
        }
    };
    L.fxLonger = function(channel, control, value) {
        if (pressed(value)) {
            script.triggerControl(BEAT_FX_SLOT, "beats_double", 50);
        }
    };

    // ---------------------------------------------------------------- lights

    var follow = function(group, key, status, note, test) {
        var show = function(v) {
            light(status, note, test ? test(v) : v > 0);
        };
        var c = engine.makeConnection(group, key, show);
        if (c) {
            connections.push(c);
            c.trigger();
        }
    };

    var lightDeck = function(deck) {
        var group = groupOf(deck);
        var s = deckStatus(deck);
        var pads = padStatus(deck);
        follow(group, "play_indicator", s, 0x0B);
        follow(group, "cue_indicator", s, 0x0C);
        follow(group, "sync_enabled", s, 0x58);
        follow(group, "pfl", s, 0x54);
        follow(group, "loop_enabled", s, 0x10);
        follow(group, "loop_enabled", s, 0x11);
        follow(group, "loop_enabled", s, 0x4D);
        for (var i = 0; i < 8; i++) {
            follow(group, "hotcue_" + (i + 1) + "_status", pads, HOT_CUE + i);
            follow(group, "beatloop_" + fmt(LOOPS[i]) + "_enabled", pads, BEAT_LOOP + i);
            follow("[Sampler" + (i + 1) + "]", "track_loaded", pads, SAMPLER + i);
        }
    };

    L.init = function() {
        lightDeck(1);
        lightDeck(2);
        follow(BEAT_FX_SLOT, "enabled", 0x94, 0x47);
        follow(BEAT_FX_SLOT, "enabled", 0x95, 0x47);
        midi.sendSysexMsg(KEEP_ALIVE, KEEP_ALIVE.length);
        timers.push(engine.beginTimer(250, function() {
            midi.sendSysexMsg(KEEP_ALIVE, KEEP_ALIVE.length);
        }));
    };

    L.shutdown = function() {
        timers.forEach(function(t) {
            engine.stopTimer(t);
        });
        timers = [];
        connections.forEach(function(c) {
            c.disconnect();
        });
        connections = [];
        [1, 2].forEach(function(deck) {
            var s = deckStatus(deck);
            [0x0B, 0x0C, 0x58, 0x54, 0x10, 0x11, 0x4D].forEach(function(note) {
                light(s, note, false);
            });
            for (var i = 0; i < 0x80; i++) {
                light(padStatus(deck), i, false);
            }
        });
    };
}(PioneerDDJFLX4Lite));
