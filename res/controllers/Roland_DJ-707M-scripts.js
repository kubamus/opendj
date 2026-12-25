/*
 * Roland DJ-707M mapping for openDJ.
 *
 * Derived from the Roland DJ-505 mapping for Mixxx by Jan Holthuis
 * (GPL-2.0-or-later), which this file started from: the DJ-707M belongs to
 * the same family of Serato controllers and Roland's MIDI implementation
 * chart for it (version 1.02, 13 August 2019) lists the same messages for
 * the transport, mixer, performance pads, effects and browser. Changed for
 * the DJ-707M from that chart:
 *
 * - The pad mode buttons send other note numbers (see DJ707M.PadMode) and
 *   their lights are set by the controller, not over MIDI.
 * - There is no TR-S drum machine and no row of loop buttons. AUTO LOOP and
 *   MANUAL LOOP are pad modes.
 * - The VINYL button switches the platter between scratching and bending;
 *   SHIFT + VINYL is slip.
 * - The platter has no light ring.
 * - The microphone, booth, zone, master and headphone controls act inside
 *   the DJ-707M's own mixer and are not mapped.
 * - Left out because openDJ has no control for them yet: the Cue Loop, Saved
 *   Flip, Saved Loop, Slicer and Slicer Loop pad modes, the hot cue colour
 *   steps on PARAMETER -/+, VIEW and the leader blink of the SYNC light.
 * - Left out because the chart does not give their values: the CROSS FADER
 *   switches of the channels and the CROSS FADER CURVE knob.
 *
 * Like the DJ-505, the controller is expected to enter "Serato" mode when it
 * receives the SysEx messages sent in init(), and to stay in it while it
 * gets the keep-alive message 0xBF 0x64 0x00. In that mode every light has
 * to be set over MIDI. Roland's chart confirms SysEx is recognized but does
 * not describe these messages, so this has to be checked on the hardware.
 *
 * Not tried on a DJ-707M yet.
 */

var DJ707M = {};

/////////////////
// Tweakables. //
/////////////////

DJ707M.stripSearchScaling = 0.15;
DJ707M.tempoRange = [0.08, 0.16, 0.5];
DJ707M.autoShowFourDecks = false;
DJ707M.auxGroup = "Auxiliary1";  // AUX IN


///////////
// Code. //
///////////

DJ707M.init = function() {
    DJ707M.shiftButton = function(channel, control, value, _status, _group) {
        DJ707M.deck.concat(DJ707M.effectUnit, [DJ707M.sampler, DJ707M.browseEncoder]).forEach(
            value ? function(module) { module.shift(); } : function(module) { module.unshift(); }
        );
    };

    DJ707M.deck = [];
    for (let i = 0; i < 4; i++) {
        DJ707M.deck[i] = new DJ707M.Deck(i + 1, i);
        DJ707M.deck[i].setCurrentDeck("[Channel" + (i + 1) + "]");
    }


    DJ707M.leftLoadTrackButton = new components.Button({
        group: "[Channel1]",
        midi: [0x9F, 0x02],
        unshift: function() {
            this.inKey = "LoadSelectedTrack";
        },
        shift: function() {
            this.inKey = "eject";
        },
        input: function(channel, control, value, status, _group) {
            this.send(this.isPress(channel, control, value, status) ? this.on : this.off);
            components.Button.prototype.input.apply(this, arguments);
        },
    });
    DJ707M.deck3Button = new DJ707M.DeckToggleButton({
        midi: [0x90, 0x08],
        decks: [1, 3],
        loadTrackButton: DJ707M.leftLoadTrackButton,
    });

    DJ707M.rightLoadTrackButton = new components.Button({
        group: "[Channel2]",
        midi: [0x9F, 0x02],
        unshift: function() {
            this.inKey = "LoadSelectedTrack";
        },
        shift: function() {
            this.inKey = "eject";
        },
        input: function(channel, control, value, status, _group) {
            this.send(this.isPress(channel, control, value, status) ? this.on : this.off);
            components.Button.prototype.input.apply(this, arguments);
        },
    });
    DJ707M.deck4Button = new DJ707M.DeckToggleButton({
        midi: [0x91, 0x08],
        decks: [2, 4],
        loadTrackButton: DJ707M.rightLoadTrackButton,
    });

    DJ707M.sampler = new DJ707M.Sampler();

    DJ707M.effectUnit = [];
    for (let i = 0; i <= 1; i++) {
        DJ707M.effectUnit[i] = new components.EffectUnit([i + 1, i + 3]);
        DJ707M.effectUnit[i].sendShifted = true;
        DJ707M.effectUnit[i].shiftOffset = 0x0B;
        DJ707M.effectUnit[i].shiftControl = true;
        DJ707M.effectUnit[i].enableButtons[1].midi = [0x98 + i, 0x00];
        DJ707M.effectUnit[i].enableButtons[2].midi = [0x98 + i, 0x01];
        DJ707M.effectUnit[i].enableButtons[3].midi = [0x98 + i, 0x02];
        DJ707M.effectUnit[i].effectFocusButton.midi = [0x98 + i, 0x04];
        DJ707M.effectUnit[i].knobs[1].midi = [0xB8 + i, 0x00];
        DJ707M.effectUnit[i].knobs[2].midi = [0xB8 + i, 0x01];
        DJ707M.effectUnit[i].knobs[3].midi = [0xB8 + i, 0x02];
        DJ707M.effectUnit[i].dryWetKnob.midi = [0xB8 + i, 0x03];
        DJ707M.effectUnit[i].dryWetKnob.input = function(channel, control, value, _status, _group) {
            if (value === 1) {
                // 0.05 is an example. Adjust that value to whatever works well for your controller.
                this.inSetParameter(this.inGetParameter() + 0.05);
            } else if (value === 127) {
                this.inSetParameter(this.inGetParameter() - 0.05);
            }
        };
        for (let j = 1; j <= 4; j++) {
            DJ707M.effectUnit[i].enableOnChannelButtons.addButton("Channel" + j);
            DJ707M.effectUnit[i].enableOnChannelButtons["Channel" + j].midi = [0x98 + i, 0x04 + j];
        }
        DJ707M.effectUnit[i].enableOnChannelButtons.addButton(DJ707M.auxGroup);
        DJ707M.effectUnit[i].enableOnChannelButtons[DJ707M.auxGroup].midi = [0x98 + i, 0x09];
        DJ707M.effectUnit[i].init();
    }

    engine.makeConnection("[Channel3]", "track_loaded", DJ707M.autoShowDecks);
    engine.makeConnection("[Channel4]", "track_loaded", DJ707M.autoShowDecks);

    if (engine.getValue("[App]", "num_samplers") < 16) {
        engine.setValue("[App]", "num_samplers", 16);
    }

    // Send Serato SysEx messages to request initial state and unlock pads
    midi.sendSysexMsg([0xF0, 0x00, 0x20, 0x7F, 0x00, 0xF7], 6);
    midi.sendSysexMsg([0xF0, 0x00, 0x20, 0x7F, 0x01, 0xF7], 6);

    // Send "keep-alive" message to keep controller in Serato mode
    engine.beginTimer(500, () => {
        midi.sendShortMsg(0xBF, 0x64, 0x00);
    });

    // Reset LEDs
    DJ707M.deck3Button.trigger();
    DJ707M.deck4Button.trigger();
    for (let i = 0; i < 4; i++) {
        DJ707M.deck[i].reconnectComponents();
    }
};

DJ707M.autoShowDecks = function(_value, _group, _control) {
    const anyLoaded = engine.getValue("[Channel3]", "track_loaded") || engine.getValue("[Channel4]", "track_loaded");
    if (!DJ707M.autoShowFourDecks) {
        return;
    }
    engine.setValue("[Master]", "show_4decks", anyLoaded);
};

DJ707M.shutdown = function() {
};


// SELECT knob. Turning it moves through the track list, with SHIFT through
// the lists on the side. Roland's chart gives the turn as steps around 64
// (63 and below to the left, 65 and above to the right); the DJ-505 sends 127
// and 1 for one step, so both are read.
DJ707M.browseEncoder = new components.Encoder({
    unshift: function() {
        this.shifted = false;
    },
    shift: function() {
        this.shifted = true;
    },
    input: function(channel, control, value, _status, _group) {
        let steps;
        if (value === 1) {
            steps = 1;
        } else if (value === 127) {
            steps = -1;
        } else {
            steps = value - 64;
        }
        if (steps === 0) {
            return;
        }
        // 0x01 is SELECT + SHIFT
        if (control === 0x01 || this.shifted) {
            engine.setValue("[Playlist]", "SelectPlaylist", steps);
        } else {
            engine.setValue("[Browse]", "move", steps);
        }
    }
});

DJ707M.crossfader = new components.Pot({
    midi: [0xBF, 0x08],
    group: "[Master]",
    inKey: "crossfader",
    input: function() {
        // We need a weird max. for the crossfader to make it cut cleanly.
        // However, components.js resets max. to 0x3fff when the first value is
        // received. Hence, we need to set max. here instead of within the
        // constructor.
        this.max = (0x7f<<7) + 0x70;
        components.Pot.prototype.input.apply(this, arguments);
    }
});
// Input select switch of a channel: on PC the deck plays, on anything else
// the channel carries the input plugged into the controller.
DJ707M.setChannelInput = function(channel, control, value, _status, _group) {
    const channelgroup = "[Channel" + (channel + 1) + "]";
    engine.setValue(channelgroup, "passthrough", (value === 0x00) ? 0 : 1);
};

DJ707M.Deck = function(deckNumbers, offset) {
    components.Deck.call(this, deckNumbers);

    // VINYL: with it lit, touching the top of the platter scratches; with
    // it off the whole platter bends the pitch. SHIFT + VINYL is slip.
    const deck = this;
    this.vinylMode = true;
    this.vinylButton = new components.Button({
        midi: [0x90 + offset, 0x07],
        group: "[Channel" + deckNumbers + "]",
        unshift: function() {
            this.shifted = false;
        },
        shift: function() {
            this.shifted = true;
        },
        input: function(channel, control, value, status, _group) {
            if (!this.isPress(channel, control, value, status)) {
                return;
            }
            if (this.shifted) {
                script.toggleControl(this.group, "slip_enabled");
            } else {
                deck.vinylMode = !deck.vinylMode;
                if (!deck.vinylMode) {
                    engine.scratchDisable(script.deckFromGroup(this.group));
                }
                this.trigger();
            }
        },
        connect: function() {},
        disconnect: function() {},
        trigger: function() {
            this.send(deck.vinylMode ? this.on : this.off);
        },
    });

    engine.setValue(this.currentDeck, "rate_dir", -1);
    this.tempoFader = new components.Pot({
        group: "[Channel" + deckNumbers + "]",
        midi: [0xB0 + offset, 0x09],
        connect: function() {
            engine.softTakeover(this.group, "pitch", true);
            engine.softTakeover(this.group, "rate", true);
            components.Pot.prototype.connect.apply(this, arguments);
        },
        unshift: function() {
            this.inKey = "rate";
            this.inSetParameter = components.Pot.prototype.inSetParameter;
            engine.softTakeoverIgnoreNextValue(this.group, "pitch");
        },
        shift: function() {
            this.inKey = "pitch";
            this.inSetParameter = function(value) {
                // Scale to interval ]-7…7[; invert direction as per controller
                // labeling.
                value = 14 * value - 7;
                value *= -1;
                components.Pot.prototype.inSetValue.call(this, value);
            };
            engine.softTakeoverIgnoreNextValue(this.group, "rate");
        }
    });


    // ============================= JOG WHEELS =================================
    this.wheelTouch = function(channel, control, value, _status, _group) {
        if (value === 0x7F && !this.isShifted && this.vinylMode) {
            const alpha = 1.0/8;
            const beta = alpha/32;
            engine.scratchEnable(script.deckFromGroup(this.currentDeck), 512, 45, alpha, beta);
        } else {    // If button up
            engine.scratchDisable(script.deckFromGroup(this.currentDeck));
        }
    };

    this.wheelTurn = function(channel, control, value, _status, _group) {
        // When the jog wheel is turned in clockwise direction, value is
        // greater than 64 (= 0x40). If it's turned in counter-clockwise
        // direction, the value is smaller than 64.
        const newValue = value - 64;
        const deck = script.deckFromGroup(this.currentDeck);
        if (engine.isScratching(deck)) {
            engine.scratchTick(deck, newValue); // Scratch!
        } else if (this.isShifted) {
            const oldPos = engine.getValue(this.currentDeck, "playposition");
            // Since ‘playposition’ is normalized to unity, we need to scale by
            // song duration in order for the jog wheel to cover the same amount
            // of time given a constant turning angle.
            const duration = engine.getValue(this.currentDeck, "duration");
            const newPos = Math.max(0, oldPos + (newValue * DJ707M.stripSearchScaling / duration));
            engine.setValue(this.currentDeck, "playposition", newPos); // Strip search
        } else {
            engine.setValue(this.currentDeck, "jog", newValue); // Pitch bend
        }
    };

    // ========================== PERFORMANCE PADS ==============================

    this.padSection = new DJ707M.PadSection(this, offset);
    this.keylock = new components.Button({
        midi: [0x90 + offset, 0x0D],
        sendShifted: true,
        shiftControl: true,
        shiftOffset: 1,
        outKey: "keylock",
        currentRangeIndex: (DJ707M.tempoRange.indexOf(engine.getValue("[Channel" + deckNumbers + "]", "rateRange"))) ? DJ707M.tempoRange.indexOf(engine.getValue("[Channel" + deckNumbers + "]", "rateRange")) : 0,
        unshift: function() {
            this.inKey = "keylock";
            this.input = components.Button.prototype.input;
            this.type = components.Button.prototype.types.toggle;
        },
        shift: function() {
            this.inKey = "rateRange";
            this.type = undefined;
            this.input = function(channel, control, value, status, _group) {
                if (this.isPress(channel, control, value, status)) {
                    this.currentRangeIndex++;
                    if (this.currentRangeIndex >= DJ707M.tempoRange.length) {
                        this.currentRangeIndex = 0;
                    }
                    this.inSetValue(DJ707M.tempoRange[this.currentRangeIndex]);
                }
            };
        },
    });

    // RANGE, SYNC OFF and "return to the beginning" have notes of their own
    // in Roland's chart, so they don't depend on the SHIFT state kept here.
    this.rangeButton = function(_channel, _control, value, _status, group) {
        if (!value) {
            return;
        }
        let index = DJ707M.tempoRange.indexOf(engine.getValue(group, "rateRange"));
        index = (index + 1) % DJ707M.tempoRange.length;
        engine.setValue(group, "rateRange", DJ707M.tempoRange[index]);
    };
    this.syncOff = function(_channel, _control, value, _status, group) {
        if (value) {
            engine.setValue(group, "sync_enabled", 0);
        }
    };
    this.returnToStart = function(_channel, _control, value, _status, group) {
        engine.setValue(group, "start_stop", value ? 1 : 0);
    };

    // ============================= TRANSPORT ==================================

    this.cue = new components.CueButton({
        midi: [0x90 + offset, 0x01],
        reverseRollOnShift: false,
        input: function(channel, control, value, status, group) {
            components.CueButton.prototype.input.call(this, channel, control, value, status, group);
            if (value) {
                return;
            }
            const state = engine.getValue(group, "cue_indicator");
            if (state) {
                this.trigger();
            }
        }
    });

    this.play = new components.PlayButton({
        midi: [0x90 + offset, 0x00],
    });

    this.sync = new components.Button({
        midi: [0x90 + offset, 0x02],
        group: "[Channel" + deckNumbers + "]",
        outKey: "sync_enabled",
        output: function(value, _group, _control) {
            // SYNC (note 2) lights the button, SYNC OFF (note 3) puts it out.
            midi.sendShortMsg(this.midi[0], value ? 0x02 : 0x03, this.on);
        },
        input: function(channel, control, value, _status, _group) {
            if (value) {
                this.longPressTimer = engine.beginTimer(this.longPressTimeout, () => {
                    this.onLongPress();
                    this.longPressTimer = 0;
                }, true);
            } else if (this.longPressTimer !== 0) {
                // Button released after short press
                engine.stopTimer(this.longPressTimer);
                this.longPressTimer = 0;
                this.onShortPress();
            }
        },
        unshift: function() {
            this.onShortPress = function() {
                script.triggerControl(this.group, "beatsync", 1);
            };
            this.onLongPress = function() {
                if (engine.getValue(this.group, "sync_enabled")) {
                    // If already explicit leader, reset explicit state
                    // (setting it to 0 may still make it implicit leader and
                    // immediately resetting it to 1).
                    const value = (engine.getValue(this.group, "sync_leader") === 2) ? 0 : 2;
                    engine.setValue(this.group, "sync_leader", value);
                } else {
                    engine.setValue(this.group, "sync_enabled", 1);
                }
            };
        },
        shift: function() {
            this.onShortPress = function() {
                engine.setValue(this.group, "sync_enabled", 0);
            };
            this.onLongPress = function() {
                script.toggleControl(this.group, "quantize");
            };
        },
    });

    // =============================== MIXER ====================================
    this.pregain = new components.Pot({
        midi: [0xB0 + offset, 0x16],
        group: "[Channel" + deckNumbers + "]",
        inKey: "pregain",
    });

    this.eqKnob = [];
    for (let k = 1; k <= 3; k++) {
        this.eqKnob[k] = new components.Pot({
            midi: [0xB0 + offset, 0x20 - k],
            group: "[EqualizerRack1_" + this.currentDeck + "_Effect1]",
            inKey: "parameter" + k,
        });
    }

    this.filter = new components.Pot({
        midi: [0xB0 + offset, 0x1A],
        group: "[QuickEffectRack1_" + this.currentDeck + "]",
        inKey: "super1",
    });

    this.pfl = new components.Button({
        midi: [0x90 + offset, 0x1B],
        group: "[Channel" + deckNumbers + "]",
        type: components.Button.prototype.types.toggle,
        inKey: "pfl",
        outKey: "pfl",
    });

    this.volume = new components.Pot({
        midi: [0xB0 + offset, 0x1C],
        group: "[Channel" + deckNumbers + "]",
        inKey: "volume",
    });

    this.vuMeter = new components.Component({
        midi: [0xB0 + offset, 0x1F],
        group: "[Channel" + deckNumbers + "]",
        outKey: "vu_meter",
        output: function(value, group, _control) {
            // The red LEDs light up with MIDI values greater than 0x24. The
            // maximum brightness is reached at value 0x28. Red LEDs should
            // only be illuminated if the track is clipping.
            if (engine.getValue(group, "peak_indicator") === 1) {
                value = 0x28;
            } else {
                value = Math.round(value * 0x24);
            }
            this.send(value);
        },
    });
};

DJ707M.Deck.prototype = Object.create(components.Deck.prototype);


DJ707M.DeckToggleButton = function(options) {
    this.secondaryDeck = false;
    components.Button.call(this, options);
};
DJ707M.DeckToggleButton.prototype = Object.create(components.Button.prototype);
DJ707M.DeckToggleButton.prototype.input = function(channel, control, value, status, _group) {
    if (this.isPress(channel, control, value, status)) {
        // Button was pressed
        this.longPressTimer = engine.beginTimer(
            this.longPressTimeout,
            () => { this.isLongPressed = true; },
            true
        );
        this.secondaryDeck = !this.secondaryDeck;
    } else if (this.isLongPressed) {
        // Button was released after long press
        this.isLongPressed = false;
        this.secondaryDeck = !this.secondaryDeck;
    } else {
        // Button was released after short press
        engine.stopTimer(this.longPressTimer);
        this.longPressTimer = null;
        return;
    }

    this.trigger();
};
DJ707M.DeckToggleButton.prototype.trigger = function() {
    this.send(this.secondaryDeck ? this.on : this.off);
    const newGroup = "[Channel" + (this.secondaryDeck ? this.decks[1] : this.decks[0]) + "]";
    if (this.loadTrackButton.group !== newGroup) {
        this.loadTrackButton.group = newGroup;
        this.loadTrackButton.disconnect();
        this.loadTrackButton.connect();
        this.loadTrackButton.trigger();
    }
};


//////////////////////////////
// Sampler.                 //
//////////////////////////////

DJ707M.Sampler = function() {
    components.ComponentContainer.call(this);

    // SAMPLER knob: the level of every sampler
    this.levelKnob = new components.Pot({
        group: "[Sampler1]",
        inKey: "volume",
        input: function(_channel, _control, _value, _status, _group) {
            components.Pot.prototype.input.apply(this, arguments);
            const volume = this.inGetParameter();
            for (let i = 2; i <= 16; i++) {
                engine.setValue("[Sampler" + i + "]", this.inKey, volume);
            }
        },
    });
};

DJ707M.Sampler.prototype = Object.create(components.ComponentContainer.prototype);


DJ707M.PadMode = {
    HOTCUE: 0x00,
    CUELOOP: 0x01,
    FLIP: 0x02,
    AUTOLOOP: 0x03,
    ROLL: 0x04,
    MANUALLOOP: 0x05,
    SAVEDLOOP: 0x06,
    SLICER: 0x07,
    SLICERLOOP: 0x08,
    SAMPLER: 0x09,
    PITCHPLAY: 0x0A,
    VELOCITYSAMPLER: 0x0B,
};

DJ707M.PadColor = {
    OFF: 0x00,
    RED: 0x01,
    ORANGE: 0x02,
    BLUE: 0x03,
    YELLOW: 0x04,
    APPLEGREEN: 0x05,
    MAGENTA: 0x06,
    CELESTE: 0x07,
    PURPLE: 0x08,
    APRICOT: 0x09,
    CORAL: 0x0A,
    AZURE: 0x0B,
    TURQUOISE: 0x0C,
    AQUAMARINE: 0x0D,
    GREEN: 0x0E,
    WHITE: 0x0F,
    DIM_MODIFIER: 0x10,
};

DJ707M.PadColorMap = new ColorMapper({
    0xCC0000: DJ707M.PadColor.RED,
    0xCC4400: DJ707M.PadColor.CORAL,
    0xCC8800: DJ707M.PadColor.ORANGE,
    0xCCCC00: DJ707M.PadColor.YELLOW,
    0x88CC00: DJ707M.PadColor.GREEN,
    0x00CC00: DJ707M.PadColor.APPLEGREEN,
    0x00CC88: DJ707M.PadColor.AQUAMARINE,
    0x00CCCC: DJ707M.PadColor.TURQUOISE,
    0x0088CC: DJ707M.PadColor.CELESTE,
    0x0000CC: DJ707M.PadColor.BLUE,
    0x4400CC: DJ707M.PadColor.AZURE,
    0x8800CC: DJ707M.PadColor.PURPLE,
    0xCC00CC: DJ707M.PadColor.MAGENTA,
    0xCC0044: DJ707M.PadColor.RED,
    0xFFCCCC: DJ707M.PadColor.APRICOT,
    0xFFFFFF: DJ707M.PadColor.WHITE,
});

DJ707M.PadSection = function(deck, offset) {
    /*
     * The pad mode buttons send these notes (Roland's chart, channels 5-8).
     * Their lights are not set over MIDI; the pads' are, with the colours
     * in DJ707M.PadColor (0x00-0x0F, plus 0x10 for dim).
     *
     *   Note  Mode               Here
     *   ----  -----------------  ------------------------------------------
     *   0x00  Hot Cue            hot cues
     *   0x01  Cue Loop           not mapped
     *   0x02  Saved Flip         not mapped
     *   0x03  Auto Loop          beat loops, 1/8 to 16 beats
     *   0x04  Loop Roll          loop rolls
     *   0x05  Manual Loop        in, out, exit/reloop, on/off, 1/2X, 2X, move
     *   0x06  Saved Loop         not mapped
     *   0x07  Slicer             not mapped
     *   0x08  Slicer Loop        not mapped
     *   0x09  Sampler            samplers 1-8
     *   0x0A  Pitch Play         pitch play
     *   0x0B  Velocity Sampler   samplers 1-8, level from how hard the pad is hit
     */
    components.ComponentContainer.call(this);
    this.modes = {
        // This need to be an object so that a recursive reconnectComponents
        // call won't influence all modes at once
        "hotcue": new DJ707M.HotcueMode(deck, offset),
        "autoloop": new DJ707M.AutoLoopMode(deck, offset),
        "roll": new DJ707M.RollMode(deck, offset),
        "manualloop": new DJ707M.ManualLoopMode(deck, offset),
        "sampler": new DJ707M.SamplerMode(deck, offset),
        "velocitysampler": new DJ707M.VelocitySamplerMode(deck, offset),
        "pitchplay": new DJ707M.PitchPlayMode(deck, offset),
    };
    this.offset = offset;

    // Start in Hotcue Mode
    this.setPadMode(DJ707M.PadMode.HOTCUE);
};

DJ707M.PadSection.prototype = Object.create(components.ComponentContainer.prototype);

DJ707M.PadSection.prototype.controlToPadMode = function(control) {
    let mode;
    switch (control) {
    case DJ707M.PadMode.HOTCUE:
        mode = this.modes.hotcue;
        break;
    case DJ707M.PadMode.AUTOLOOP:
        mode = this.modes.autoloop;
        break;
    case DJ707M.PadMode.ROLL:
        mode = this.modes.roll;
        break;
    case DJ707M.PadMode.MANUALLOOP:
        mode = this.modes.manualloop;
        break;
    case DJ707M.PadMode.SAMPLER:
        mode = this.modes.sampler;
        break;
    case DJ707M.PadMode.VELOCITYSAMPLER:
        mode = this.modes.velocitysampler;
        break;
    case DJ707M.PadMode.PITCHPLAY:
        mode = this.modes.pitchplay;
        break;
    // Cue Loop, Saved Flip, Saved Loop, Slicer and Slicer Loop have no
    // counterpart yet: the pads keep the mode they had.
    }

    return mode;
};

DJ707M.PadSection.prototype.padModeButtonPressed = function(channel, control, value, _status, _group) {
    if (value) {
        this.setPadMode(control);
    }
};

DJ707M.PadSection.prototype.paramButtonPressed = function(channel, control, value, status, group) {
    if (!this.currentMode) {
        return;
    }
    let button;
    switch (control) {
    case 0x2A: // PARAMETER 2 -
        if (this.currentMode.param2MinusButton) {
            button = this.currentMode.param2MinusButton;
            break;
        }
        /* falls through */
    case 0x28: // PARAMETER -
        button = this.currentMode.paramMinusButton;
        break;
    case 0x2B: // PARAMETER 2 +
        if (this.currentMode.param2PlusButton) {
            button = this.currentMode.param2PlusButton;
            break;
        }
        /* falls through */
    case 0x29: // PARAMETER +
        button = this.currentMode.paramPlusButton;
        break;
    }
    if (button) {
        button.input(channel, control, value, status, group);
    }
};

DJ707M.PadSection.prototype.setPadMode = function(control) {
    const newMode = this.controlToPadMode(control);

    // Exit early if the requested mode is already active or not mapped
    if (newMode === this.currentMode || newMode === undefined) {
        return;
    }

    if (this.currentMode) {
        this.currentMode.forEachComponent(function(component) {
            component.disconnect();
        });
    }

    if (newMode) {
        // Set the correct shift state for the new mode. For example, if the
        // user is in HOT CUE mode and wants to switch to CUE LOOP mode, you
        // need to press [SHIFT]+[HOT CUE]. Pressing [SHIFT] will make the HOT
        // CUE mode pads become shifted.
        // When you're in CUE LOOP mode and want to switch back to
        // HOT CUE mode, the user need to press HOT CUE (without holding
        // SHIFT). However, the HOT CUE mode pads are still shifted even though
        // the user is not pressing [SHIFT] because they never got the unshift
        // event (the [SHIFT] button was released in CUE LOOP mode, not in HOT
        // CUE mode).
        // Hence, it's necessary to set the correct shift state when switching
        // modes.
        if (this.isShifted) {
            newMode.shift();
        } else {
            newMode.unshift();
        }

        newMode.forEachComponent(function(component) {
            component.connect();
            component.trigger();
        });
    }
    this.currentMode = newMode;
};

DJ707M.PadSection.prototype.padPressed = function(channel, control, value, status, group) {
    const i = control - ((control >= 0x1C) ? 0x1C : 0x14);
    if (this.currentMode) {
        this.currentMode.pads[i].input(channel, control, value, status, group);
    }
};

DJ707M.HotcueMode = function(deck, offset) {
    components.ComponentContainer.call(this);
    this.color = DJ707M.PadColor.WHITE;

    this.pads = new components.ComponentContainer();
    for (let i = 0; i <= 7; i++) {
        this.pads[i] = new components.HotcueButton({
            midi: [0x94 + offset, 0x14 + i],
            sendShifted: true,
            shiftControl: true,
            shiftOffset: 8,
            number: i + 1,
            group: deck.currentDeck,
            on: this.color,
            off: this.color + DJ707M.PadColor.DIM_MODIFIER,
            colorMapper: DJ707M.PadColorMap,
            outConnect: false,
        });
    }
    this.param2MinusButton = new components.Button({
        midi: [0x94 + offset, 0x2A],
        group: deck.currentDeck,
        outKey: "beats_translate_earlier",
        inKey: "beats_translate_earlier",
    });
    this.param2PlusButton = new components.Button({
        midi: [0x94 + offset, 0x2B],
        group: deck.currentDeck,
        outKey: "beats_translate_later",
        inKey: "beats_translate_later",
    });
};
DJ707M.HotcueMode.prototype = Object.create(components.ComponentContainer.prototype);

DJ707M.AutoLoopMode = function(deck, offset) {
    components.ComponentContainer.call(this);
    this.color = DJ707M.PadColor.BLUE;
    this.pads = new components.ComponentContainer();
    const sizes = ["0.125", "0.25", "0.5", "1", "2", "4", "8", "16"];
    for (let i = 0; i <= 7; i++) {
        this.pads[i] = new components.Button({
            midi: [0x94 + offset, 0x14 + i],
            sendShifted: true,
            shiftControl: true,
            shiftOffset: 8,
            group: deck.currentDeck,
            inKey: "beatloop_" + sizes[i] + "_toggle",
            outKey: "beatloop_" + sizes[i] + "_enabled",
            on: this.color,
            off: this.color + DJ707M.PadColor.DIM_MODIFIER,
        });
    }
};
DJ707M.AutoLoopMode.prototype = Object.create(components.ComponentContainer.prototype);

DJ707M.ManualLoopMode = function(deck, offset) {
    components.ComponentContainer.call(this);
    this.color = DJ707M.PadColor.GREEN;
    this.pads = new components.ComponentContainer();
    // Pads 1-4: loop in, loop out, exit/reloop, loop on/off.
    // Pads 5-8: half, double, move the loop back, move it on.
    const keys = [
        ["loop_in", "loop_in"],
        ["loop_out", "loop_out"],
        ["reloop_toggle", "loop_enabled"],
        ["loop_enabled", "loop_enabled"],
        ["loop_halve", "loop_halve"],
        ["loop_double", "loop_double"],
        ["beatjump_backward", "beatjump_backward"],
        ["beatjump_forward", "beatjump_forward"],
    ];
    for (let i = 0; i <= 7; i++) {
        this.pads[i] = new components.Button({
            midi: [0x94 + offset, 0x14 + i],
            sendShifted: true,
            shiftControl: true,
            shiftOffset: 8,
            group: deck.currentDeck,
            inKey: keys[i][0],
            outKey: keys[i][1],
            type: (i === 3) ? components.Button.prototype.types.toggle : components.Button.prototype.types.push,
            on: this.color,
            off: this.color + DJ707M.PadColor.DIM_MODIFIER,
        });
    }
};
DJ707M.ManualLoopMode.prototype = Object.create(components.ComponentContainer.prototype);

DJ707M.RollMode = function(deck, offset) {
    components.ComponentContainer.call(this);
    this.color = DJ707M.PadColor.CELESTE;
    this.pads = new components.ComponentContainer();
    this.loopSize = 0.03125;
    this.minSize = 0.03125;  // 1/32
    this.maxSize = 32;

    for (let i = 0; i <= 3; i++) {
        const loopSize = (this.loopSize * Math.pow(2, i));
        this.pads[i] = new components.Button({
            midi: [0x94 + offset, 0x14 + i],
            sendShifted: true,
            shiftControl: true,
            shiftOffset: 8,
            group: deck.currentDeck,
            outKey: "beatloop_" + loopSize + "_enabled",
            inKey: "beatlooproll_" + loopSize + "_activate",
            outConnect: false,
            on: this.color,
            off: (loopSize === 0.25) ? DJ707M.PadColor.TURQUOISE : ((loopSize === 4) ? DJ707M.PadColor.AQUAMARINE : (this.color + DJ707M.PadColor.DIM_MODIFIER)),
        });
    }
    this.pads[4] = new components.Button({
        midi: [0x94 + offset, 0x18],
        sendShifted: true,
        shiftControl: true,
        shiftOffset: 8,
        group: deck.currentDeck,
        key: "beatjump_backward",
        outConnect: false,
        off: DJ707M.PadColor.RED,
        on: DJ707M.PadColor.RED + DJ707M.PadColor.DIM_MODIFIER,
    });
    this.pads[5] = new components.Button({
        midi: [0x94 + offset, 0x19],
        sendShifted: true,
        shiftControl: true,
        shiftOffset: 8,
        group: deck.currentDeck,
        outKey: "beatjump_size",
        outConnect: false,
        on: DJ707M.PadColor.ORANGE,
        off: DJ707M.PadColor.ORANGE + DJ707M.PadColor.DIM_MODIFIER,
        mode: this,
        input: function(channel, control, value, _status, _group) {
            if (value) {
                const jumpSize = engine.getValue(this.group, "beatjump_size");
                if (jumpSize > this.mode.minSize) {
                    engine.setValue(this.group, "beatjump_size", jumpSize / 2);
                }
            }
        },
        output: function(value, _group, _control) {
            this.send((value > this.mode.minSize) ? this.on : this.off);
        },
    });
    this.pads[6] = new components.Button({
        midi: [0x94 + offset, 0x1A],
        sendShifted: true,
        shiftControl: true,
        shiftOffset: 8,
        group: deck.currentDeck,
        outKey: "beatjump_size",
        outConnect: false,
        on: DJ707M.PadColor.ORANGE,
        off: DJ707M.PadColor.ORANGE + DJ707M.PadColor.DIM_MODIFIER,
        mode: this,
        input: function(channel, control, value, _status, _group) {
            if (value) {
                const jumpSize = engine.getValue(this.group, "beatjump_size");
                if (jumpSize < this.mode.maxSize) {
                    engine.setValue(this.group, "beatjump_size", jumpSize * 2);
                }
            }
        },
        output: function(value, _group, _control) {
            this.send((value < this.mode.maxSize) ? this.on : this.off);
        },
    });
    this.pads[7] = new components.Button({
        midi: [0x94 + offset, 0x1B],
        sendShifted: true,
        shiftControl: true,
        shiftOffset: 8,
        group: deck.currentDeck,
        key: "beatjump_forward",
        outConnect: false,
        off: DJ707M.PadColor.RED,
        on: DJ707M.PadColor.RED + DJ707M.PadColor.DIM_MODIFIER,
    });


    this.paramMinusButton = new components.Button({
        midi: [0x94 + offset, 0x28],
        mode: this,
        input: function(channel, control, value, _status, _group) {
            if (value) {
                if (this.mode.loopSize > this.mode.minSize) {
                    this.mode.setLoopSize(this.mode.loopSize / 2);
                }
            }
            this.send(value);
        },
    });
    this.paramPlusButton = new components.Button({
        midi: [0x94 + offset, 0x29],
        mode: this,
        input: function(channel, control, value, _status, _group) {
            if (value) {
                if (this.mode.loopSize * 8 < this.mode.maxSize) {
                    this.mode.setLoopSize(this.mode.loopSize * 2);
                }
            }
            this.send(value);
        },
    });
};
DJ707M.RollMode.prototype = Object.create(components.ComponentContainer.prototype);
DJ707M.RollMode.prototype.setLoopSize = function(loopSize) {
    this.loopSize = loopSize;
    for (let i = 0; i <= 3; i++) {
        const padLoopSize = (this.loopSize * Math.pow(2, i));
        this.pads[i].inKey = "beatlooproll_" + padLoopSize + "_activate";
        this.pads[i].outKey = "beatloop_" + padLoopSize + "_enabled";
        this.pads[i].off = (padLoopSize === 0.25) ? DJ707M.PadColor.TURQUOISE : ((padLoopSize === 4) ? DJ707M.PadColor.AQUAMARINE : (this.color + DJ707M.PadColor.DIM_MODIFIER));
    }
    this.reconnectComponents();
};

DJ707M.SamplerMode = function(deck, offset) {
    components.ComponentContainer.call(this);
    this.color = DJ707M.PadColor.MAGENTA;
    this.pads = new components.ComponentContainer();
    for (let i = 0; i <= 7; i++) {
        this.pads[i] = new components.SamplerButton({
            midi: [0x94 + offset, 0x14 + i],
            sendShifted: true,
            shiftControl: true,
            shiftOffset: 8,
            number: i + 1,
            outConnect: false,
            on: this.color,
            off: this.color + DJ707M.PadColor.DIM_MODIFIER,
        });
    }
};
DJ707M.SamplerMode.prototype = Object.create(components.ComponentContainer.prototype);

DJ707M.VelocitySamplerMode = function(deck, offset) {
    components.ComponentContainer.call(this);
    this.color = DJ707M.PadColor.PURPLE;
    this.pads = new components.ComponentContainer();
    for (let i = 0; i <= 7; i++) {
        this.pads[i] = new components.SamplerButton({
            midi: [0x94 + offset, 0x14 + i],
            sendShifted: true,
            shiftControl: true,
            shiftOffset: 8,
            number: i + 1,
            outConnect: false,
            on: this.color,
            off: this.color + DJ707M.PadColor.DIM_MODIFIER,
            volumeByVelocity: true,
        });
    }
};
DJ707M.VelocitySamplerMode.prototype = Object.create(components.ComponentContainer.prototype);

DJ707M.PitchPlayMode = function(deck, offset) {
    components.ComponentContainer.call(this);

    const PitchPlayRange = {
        UP: 0,
        MID: 1,
        DOWN: 2,
    };

    this.color = DJ707M.PadColor.GREEN;
    this.cuepoint = 1;
    this.range = PitchPlayRange.MID;

    this.PerformancePad = function(n) {
        this.midi = [0x94 + offset, 0x14 + n];
        this.number = n + 1;
        this.on = this.color + DJ707M.PadColor.DIM_MODIFIER;
        this.colorMapper = DJ707M.PadColorMap;
        this.colorKey = "hotcue_" + this.number + "_color";
        components.Button.call(this);
    };
    this.PerformancePad.prototype = new components.Button({
        sendShifted: true,
        shiftControl: true,
        shiftOffset: 8,
        group: deck.currentDeck,
        mode: this,
        outConnect: false,
        off: DJ707M.PadColor.OFF,
        outputColor: function(colorCode) {
            // For colored hotcues (shifted only)
            const colorValue = this.colorMapper.getValueForNearestColor(colorCode);
            this.send((this.mode.cuepoint === this.number) ? colorValue : (colorValue + DJ707M.PadColor.DIM_MODIFIER));
        },
        unshift: function() {
            this.outKey = "pitch_adjust";
            this.output = function(_value, _group, _control) {
                let color = this.mode.color + DJ707M.PadColor.DIM_MODIFIER;
                if ((this.mode.range === PitchPlayRange.UP && this.number === 5) ||
                    (this.mode.range === PitchPlayRange.MID && this.number === 1) ||
                    (this.mode.range === PitchPlayRange.DOWN && this.number === 4)) {
                    color = DJ707M.PadColor.WHITE;
                }
                this.send(color);
            };
            this.input = function(channel, control, value, _status, _group) {
                if (value > 0) {
                    let pitchAdjust;
                    switch (this.mode.range) {
                    case PitchPlayRange.UP:
                        pitchAdjust = this.number + ((this.number <= 4) ? 4 : -5);
                        break;
                    case PitchPlayRange.MID:
                        pitchAdjust = this.number - ((this.number <= 4) ? 1 : 9);
                        break;
                    case PitchPlayRange.DOWN:
                        pitchAdjust = this.number - ((this.number <= 4) ? 4 : 12);
                    }
                    engine.setValue(this.group, "pitch_adjust", pitchAdjust);
                    engine.setValue(this.group, "hotcue_" + this.mode.cuepoint + "_activate", value);
                }
            };
            this.connect = function() {
                components.Button.prototype.connect.call(this); // call parent connect

                if (this.connections[1] !== undefined) {
                    // Necessary, since trigger() apparently also triggers disconnected connections
                    this.connections.pop();
                }
            };
            if (this.connections[0] !== undefined) {
                this.disconnect();
                this.connect();
                this.trigger();
            }
        },
        shift: function() {
            this.outKey = "hotcue_" + this.number + "_enabled";
            this.output = function(value, _group, _control) {
                const outval = this.outValueScale(value);
                if (this.colorKey !== undefined && outval !== this.off) {
                    this.outputColor(engine.getValue(this.group, this.colorKey));
                } else {
                    this.send(DJ707M.PadColor.OFF);
                }
            };
            this.input = function(channel, control, value, _status, _group) {
                if (value > 0 && this.mode.cuepoint !== this.number && engine.getValue(this.group, "hotcue_" + this.number + "_enabled")) {
                    const previousCuepoint = this.mode.cuepoint;
                    this.mode.cuepoint = this.number;
                    this.mode.pads[previousCuepoint - 1].trigger();
                    this.outputColor(engine.getValue(this.group, this.colorKey));
                }
            };
            this.connect = function() {
                components.Button.prototype.connect.call(this); // call parent connect
                if (undefined !== this.group && this.colorKey !== undefined) {
                    this.connections[1] = engine.makeConnection(this.group, this.colorKey, function(id) {
                        if (engine.getValue(this.group, this.outKey)) {
                            this.outputColor(id);
                        }
                    }.bind(this));
                }
            };
            if (this.connections[0] !== undefined) {
                this.disconnect();
                this.connect();
                this.trigger();
            }
        },
    });

    this.pads = new components.ComponentContainer();
    for (let n = 0; n <= 7; n++) {
        this.pads[n] = new this.PerformancePad(n);
    }

    this.paramMinusButton = new components.Button({
        midi: [0x94 + offset, 0x28],
        mode: this,
        input: function(channel, control, value, _status, _group) {
            if (value) {
                if (this.mode.range === PitchPlayRange.UP) {
                    this.mode.range = PitchPlayRange.MID;
                } else if (this.mode.range === PitchPlayRange.MID) {
                    this.mode.range = PitchPlayRange.DOWN;
                } else {
                    this.mode.range = PitchPlayRange.UP;
                }
                this.mode.forEachComponent(function(component) {
                    component.trigger();
                });
            }
            this.send(value);
        },
    });
    this.paramPlusButton = new components.Button({
        midi: [0x94 + offset, 0x29],
        mode: this,
        input: function(channel, control, value, _status, _group) {
            if (value) {
                if (this.mode.range === PitchPlayRange.UP) {
                    this.mode.range = PitchPlayRange.DOWN;
                } else if (this.mode.range === PitchPlayRange.MID) {
                    this.mode.range = PitchPlayRange.UP;
                } else {
                    this.mode.range = PitchPlayRange.MID;
                }
                this.mode.forEachComponent(function(component) {
                    component.trigger();
                });
            }
            this.send(value);
        },
    });
};
DJ707M.PitchPlayMode.prototype = Object.create(components.ComponentContainer.prototype);
