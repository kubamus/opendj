#!/usr/bin/env python3
"""openDJ's own standard DJ mappings, one for each device file.

Reads res/controllers/devices/*.opendj-device and writes a version 2
.opendj-mapping for every DJ controller or mixer whose controls send MIDI,
to res/macos/lite/mappings/. Each mapping only uses the device file's
control names (deck1.play, mixer.ch1.volume ...), so it is openDJ's own
work: no other mapping is read. openDJ Lite bundles them
(scripts/bundle-macos-appstore.sh); controllers that already have a mapping
in Lite are skipped. Files listed in KEEP were tuned by hand and are left
as they are.

    python3 scripts/generate-lite-mappings.py
"""
import json
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
DEVICES = ROOT / "res/controllers/devices"
OUT = ROOT / "res/macos/lite/mappings"
LITE_LIST = ROOT / "res/macos/lite-controllers.txt"

DJ = {"decks", "mixers", "standalone"}

# Tuned by hand after generating: never written over.
KEEP_MARK = '"generated": false'

# Controllers with a mapping in Lite already (its own FLX4 included).
COVERED_BY_NAME = {"Pioneer DDJ-FLX4", "Allen & Heath Xone:K2"}


def lite_mappings():
    out = set()
    for line in LITE_LIST.read_text().splitlines():
        line = line.strip()
        if line and not line.startswith("#"):
            out.add(line)
    return out


SCRIPT = {"file": "Lite-standard-scripts.js", "prefix": "LiteStandard"}


def deck_rows(n, name, c, controls):
    """Rows and lights for deck control `name` (without `deckN.`)."""
    ch = f"[Channel{n}]"
    rows, lights = [], []

    def light_bind(key):
        if "light" in c:
            lights.append({"control": f"deck{n}.{name}", "bind": f"{ch},{key}"})

    base = name
    if base.startswith("jog.") and c["kind"] == "jog" and c["midi"][0] == "B":
        # The wheel's turn messages: side, top, turn, scratch. A deck 3
        # layer is left out (Lite has two decks); SHIFT turns search.
        mode = c.get("mode", "").lower()
        skip = ("deck 3", "deck 4", "ring", "touch")
        if not any(w in mode for w in skip):
            fn = "LiteStandard.search" if "shift" in mode else "LiteStandard.jog"
            rows.append({"js": fn, "group": ch, "control": f"deck{n}.{name}"})
        return rows, lights
    if base in ("pfl", "gain", "level", "hi", "mid", "low", "high", "filter") and (
        base == "pfl" or c["kind"] in ("knob", "fader")
    ):
        # Mixer controls a device file names by deck.
        r, l = mixer_rows(n, "cue" if base == "pfl" else base, c)
        for x in r + l:
            x["control"] = f"deck{n}.{name}"
        return r, l
    if base in ("q", "quant"):
        base = "quantize"
    if base == "play":
        rows.append({"script": f"deck {n} play_pause"})
        light_bind("play_indicator")
    elif base == "play.shift":
        rows.append({"script": f"deck {n} goto_start"})
    elif base == "cue":
        rows.append({"bind": f"{ch},cue_default"})
        light_bind("cue_indicator")
    elif base == "sync":
        rows.append({"script": f"deck {n} sync"})
        light_bind("sync_enabled")
    elif base in ("sync.shift", "sync.long_press"):
        rows.append({"script": f"deck {n} master_deck"})
    elif base in ("keylock", "key_lock", "master_tempo"):
        rows.append({"script": f"deck {n} key_lock"})
        light_bind("keylock")
    elif base == "slip":
        rows.append({"script": f"deck {n} slip"})
        light_bind("slip_enabled")
    elif base == "quantize":
        rows.append({"script": f"deck {n} quantize"})
        light_bind("quantize")
    elif base in ("tempo", "pitch") and c["kind"] in ("fader", "knob"):
        rows.append({"bind": f"{ch},rate", "options": ["invert"]})
    elif base == "jog" and c["kind"] in ("jog", "encoder"):
        rows.append({"js": "LiteStandard.jog", "group": ch})
    elif base == "load":
        rows.append({"script": f"deck {n} load"})
    elif base in ("loop.in", "loop_in"):
        rows.append({"script": f"deck {n} loop_in"})
        light_bind("loop_enabled")
    elif base in ("loop.out", "loop_out"):
        rows.append({"script": f"deck {n} loop_out"})
    elif base in ("loop.auto", "auto", "autoloop", "loop_auto", "reloop_exit", "exit"):
        rows.append({"script": f"deck {n} loop 4"})
        light_bind("loop_enabled")
    elif base in ("loop.half", "half", "halve", "loop_half"):
        rows.append({"script": f"deck {n} loop_half"})
    elif base in ("loop.double", "double", "loop_double"):
        rows.append({"script": f"deck {n} loop_double"})
    elif base in ("beatjump.back", "track_rev", "beat_jump_back"):
        rows.append({"bind": f"{ch},beatjump_backward"})
    elif base in ("beatjump.forward", "track_fwd", "beat_jump_forward"):
        rows.append({"bind": f"{ch},beatjump_forward"})
    else:
        m = re.fullmatch(r"pad_?(\d+)(\.(shift|hot_cue_shift))?", base)
        if m and int(m.group(1)) <= 8 and c["kind"] in ("pad", "button"):
            k = int(m.group(1))
            if m.group(2):
                rows.append({"bind": f"{ch},hotcue_{k}_clear"})
            else:
                rows.append({"bind": f"{ch},hotcue_{k}_activate"})
                light_bind(f"hotcue_{k}_enabled")
    for r in rows:
        r["control"] = f"deck{n}.{name}"
    return rows, lights


# Names some device files use for a channel's controls: ch1level, ch1hi ...
MIXER_ALIASES = {"level": "gain", "sweep": "filter", "fader": "volume"}

EQ = {"eq.high": 3, "hi": 3, "high": 3, "eq.mid": 2, "mid": 2, "eq.low": 1, "low": 1}


def mixer_rows(n, name, c):
    ch = f"[Channel{n}]"
    rows, lights = [], []
    control = f"mixer.ch{n}.{name}"
    knob = c["kind"] in ("fader", "knob")
    if name in ("volume", "fader") and knob:
        rows.append({"bind": f"{ch},volume"})
    elif name in ("gain", "trim", "level") and knob:
        rows.append({"bind": f"{ch},pregain"})
    elif name in EQ and knob:
        rows.append({"bind": f"[EqualizerRack1_{ch}_Effect1],parameter{EQ[name]}"})
    elif name in ("filter", "color") and knob:
        rows.append({"bind": f"[QuickEffectRack1_{ch}],super1"})
    elif name in ("cue", "pfl") and c["kind"] in ("button", "pad"):
        rows.append({"script": f"deck {n} pfl"})
        if "light" in c:
            lights.append({"control": control, "bind": f"{ch},pfl"})
    elif name == "load" and c["kind"] in ("button", "pad"):
        rows.append({"script": f"deck {n} load"})
    for r in rows:
        r["control"] = control
    return rows, lights


def top_rows(name, c):
    rows = []
    knob = c["kind"] in ("fader", "knob")
    if name in ("mixer.xfader", "mixer.crossfader", "xfader") and knob:
        rows.append({"bind": "[Master],crossfader"})
    elif name in ("mixer.master", "master", "mainvol") and knob:
        rows.append({"bind": "[Master],gain"})
    elif name in ("mixer.phones.level", "mixer.phones") and knob:
        rows.append({"bind": "[Master],headGain"})
    elif name == "mixer.phones.mix" and knob:
        rows.append({"bind": "[Master],headMix"})
    elif name in ("browse.knob", "browse") and c["kind"] in ("encoder", "jog"):
        rows.append({"js": "LiteStandard.browse", "group": "[Library]"})
    elif name == "browse.press" and c["kind"] in ("button", "pad"):
        rows.append({"bind": "[Library],MoveFocusForward", "options": ["button"]})
    else:
        m = re.fullmatch(r"browse\.load_?(\d)|load_?(\d)|load_([lr])", name)
        if m and c["kind"] in ("button", "pad"):
            side = m.group(3)
            n = int(m.group(1) or m.group(2) or (1 if side == "l" else 2))
            rows.append({"script": f"deck {n} load"})
    for r in rows:
        r["control"] = name
    return rows


def clean(name):
    """A device's name without the note some files carry on where it came from."""
    return re.sub(r"\s*-\s*Mixxx Mapping$", "", name)


def generate(device, file_name):
    controls = device["controls"]
    rows, lights = [], []
    shift = None
    for name, c in controls.items():
        if "midi" not in c:
            continue
        if name == "shift" and c["kind"] in ("button", "pad"):
            shift = name
        m = re.fullmatch(r"deck(\d)\.(.+)", name)
        lr = re.fullmatch(r"([lr])(play|cue|sync|jog|pitch|pad\d)", name)
        if lr:
            # Left and right decks named by side: lplay, rjog ...
            r, l = deck_rows(1 if lr.group(1) == "l" else 2, lr.group(2), c, controls)
            for x in r + l:
                x["control"] = name
            rows += r
            lights += l
            continue
        short = re.fullmatch(r"ch(\d)(level|hi|mid|low|sweep|cue|fader)", name)
        if short:
            word = MIXER_ALIASES.get(short.group(2), short.group(2))
            r, l = mixer_rows(int(short.group(1)), word, c)
            for x in r + l:
                x["control"] = name
            rows += r
            lights += l
            continue
        if m:
            r, l = deck_rows(int(m.group(1)), m.group(2), c, controls)
            rows += r
            lights += l
            continue
        m = re.fullmatch(r"mixer\.ch(\d)\.(.+)", name)
        if m:
            r, l = mixer_rows(int(m.group(1)), m.group(2), c)
            rows += r
            lights += l
            continue
        rows += top_rows(name, c)
    mapping = {
        "format": "opendj-mapping",
        "version": 2,
        "name": clean(device["name"]),
        "author": "openDJ",
        "description": (
            "openDJ's standard mapping, made from the controller's device file: "
            "play, cue, sync, tempo, jog, hot cues, loops, mixer and browsing. "
            "Not yet checked on the hardware."
        ),
        "licence": "GPL-2.0-or-later",
        "device": file_name,
        "generated": True,
    }
    ports = device.get("match", {}).get("midi_ports")
    if ports:
        mapping["controller"] = {"name": device["name"], "ports": ports}
    if any("js" in r for r in rows):
        mapping["scripts"] = [SCRIPT]
    if shift:
        mapping["modifiers"] = {"shift": {"type": "hold", "control": shift, "label": "SHIFT"}}
    mapping["rows"] = rows
    mapping["lights"] = lights
    return mapping


# What a usable DJ mapping needs at least.
CORE = ("play", "cue", "volume", "crossfader")


def core_of(mapping):
    text = json.dumps(mapping["rows"])
    return [w for w in CORE if w in text]


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    lite = lite_mappings()
    written, skipped = [], []
    for path in sorted(DEVICES.glob("*.opendj-device")):
        device = json.loads(path.read_text())
        name = device["name"]
        if device.get("category") not in DJ:
            skipped.append((name, "not a DJ controller"))
            continue
        if name in COVERED_BY_NAME or device.get("mapping") in lite:
            skipped.append((name, "has a mapping in Lite"))
            continue
        if not any("midi" in c for c in device["controls"].values()):
            skipped.append((name, "HID only"))
            continue
        out = OUT / f"{clean(path.stem)}.opendj-mapping"
        if out.exists() and KEEP_MARK in out.read_text():
            skipped.append((name, "tuned by hand"))
            continue
        mapping = generate(device, path.name)
        core = core_of(mapping)
        if len(core) < 2:
            skipped.append((name, f"too few standard controls ({', '.join(core) or 'none'})"))
            if out.exists():
                out.unlink()
            continue
        out.write_text(json.dumps(mapping, indent=2, ensure_ascii=False) + "\n")
        written.append((name, len(mapping["rows"]), core))
    for name, n, core in written:
        print(f"wrote  {name}: {n} rows ({', '.join(core)})")
    for name, why in skipped:
        print(f"skip   {name}: {why}")
    print(f"{len(written)} written, {len(skipped)} skipped", file=sys.stderr)


if __name__ == "__main__":
    main()
