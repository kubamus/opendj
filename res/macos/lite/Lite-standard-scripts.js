// openDJ Lite's standard mappings (res/macos/lite/mappings/, made by
// scripts/generate-lite-mappings.py): jog wheels and browse knobs.
//
// A relative knob or wheel sends its steps one of two ways: 1, 2 … one way
// and 127, 126 … the other, or 65, 66 … and 63, 62 … around 64. Small steps
// tell which: under 32 or over 96 is the first kind, near 64 the second.

var LiteStandard = {};

LiteStandard.init = function() {};
LiteStandard.shutdown = function() {};

LiteStandard.steps = function(value) {
    if (value < 32) {
        return value;
    }
    if (value > 96) {
        return value - 128;
    }
    return value - 64;
};

// Turning the wheel bends a playing deck and nudges a paused one (writes
// to jog_bend add up until the deck takes them).
LiteStandard.jog = function(channel, control, value, status, group) {
    engine.setValue(group, "jog_bend", LiteStandard.steps(value));
};

LiteStandard.browse = function(channel, control, value) {
    engine.setValue("[Library]", "MoveVertical", LiteStandard.steps(value));
};

// SHIFT + the wheel searches through the track fast.
LiteStandard.search = function(channel, control, value, status, group) {
    engine.setValue(group, "jog_search", LiteStandard.steps(value) * 75);
};
