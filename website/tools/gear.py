#!/usr/bin/env python3
"""Writes the data for the Gear page (website/gear/) into dist/gear/.

Every controller mapping in res/controllers, the planned entries in
crates/controllers/support.json and the hardware synth profiles in
crates/studio-engine/synths, each with its brand, model, status, category
and picture: the top-view photo from docs/photos if there is one, else the
Controller Editor drawing that tools/controllers.py wrote for its docs page
(with the numbers taken off). Runs in build.sh after the docs build.

Usage: gear.py <repo root> <website/dist>
"""

import json
import re
import shutil
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
from controllers import Mapping, OwnMapping, slug  # noqa: E402

# Brand labels by name prefix; the rest of the name is the model.
BRANDS = [
    ("Pioneer DJ and AlphaTheta", "Pioneer DJ / AlphaTheta"), ("Pioneer DJ", "Pioneer DJ / AlphaTheta"),
    ("Pioneer", "Pioneer DJ / AlphaTheta"), ("AlphaTheta", "Pioneer DJ / AlphaTheta"),
    ("Native Instruments", "Native Instruments"), ("Traktor", "Native Instruments"),
    ("Allen & Heath", "Allen & Heath"), ("Allen&Heath", "Allen & Heath"),
    ("Allen and Heath", "Allen & Heath"), ("American Audio", "American Audio"),
    ("Keith McMillen Instruments", "Keith McMillen"), ("Klark Teknik", "Klark Teknik (Behringer)"),
    ("DJ TechTools", "DJ TechTools"), ("Denon DJ", "Denon DJ"), ("Denon", "Denon DJ"),
    ("Kontrol DJ", "Kontrol DJ"),
    ("Icon", "Icon Pro Audio"), ("Ion", "ION Audio"), ("MIDI", "Generic MIDI"),
    ("Wireless DJ", "Apps"), ("TrakProDJ", "Apps"),
]
# Traktor names keep their "Traktor".
KEEP_PREFIX = {"Traktor"}

# The twelve categories, in menu order. A mapping names its own with
# category="..." on <controller> (or "category" in an .opendj-mapping's
# controller, or in support.json for planned gear); GUESS covers the rest.
CATEGORIES = ["decks", "mixers", "standalone", "keys", "pads", "assignable", "surfaces",
              "sequencers", "grooveboxes", "synths", "pedals", "wind"]
GUESS = [
    ("standalone", r"XDJ-|OPUS-QUAD|OMNIS-DUO|Prime 4|Prime GO|SC Live|\bAnima\b|Mixstream"),
    ("mixers", r"DJM-|euphonia|Kontrol Z\d|\bZ1\b|\bMX2\b|DDM4000|Mixer One|CMD MM|SCS\.\dm|DN-X|X1800|X1850"),
    ("surfaces", r"SMC-Mixer|P1-Nano|iControls|nanoKONTROL|US-428|X-Touch|FaderPort|Mackie"),
    ("pads", r"Launchpad|LPD8|\bMPD|nanoPAD|QuNeo|MIDI Fighter(?! Twister)|\bPush\b|Maschine|Dicer|Kontrol F1"),
    ("keys", r"KeyLab|MiniLab|Komplete Kontrol|Launchkey|SMK-25|Keyboard"),
    ("assignable", r"Twister|Xone|BCR2000|MidiControl|for light|joyMIDI|TEK2|X-Session|Launch Control|MIDImix"),
    ("sequencers", r"KeyStep|BeatStep|SQ-64"),
    ("grooveboxes", r"\bMPC\b|Circuit|MC-707"),
    ("pedals", r"FCB1010|FC-300"),
    ("wind", r"\bEWI\b|Aerophone"),
]
CATEGORY_ATTR = re.compile(r'<controller\b[^>]*\bcategory="([a-z]+)"')

# The drawing's numbers and badges come off; its colours suit the dark tiles.
BADGE = re.compile(r'<circle[^>]*fill="#(?:B69CFF|5b5770)"[^>]*/>')
TEXT = re.compile(r"<text[^>]*>.*?</text>", re.S)


def brand_and_model(name):
    for prefix, label in BRANDS:
        if name.startswith(prefix + " ") or name.startswith(prefix + ":"):
            model = name if prefix in KEEP_PREFIX else name[len(prefix):].lstrip(" :")
            return label, model or name
    first, _, rest = name.partition(" ")
    return first, rest or name


def guess(name):
    for cat, pattern in GUESS:
        if re.search(pattern, name):
            return cat
    return "decks"


def category(path, name):
    """The mapping's own category, else a guess from its name."""
    text = path.read_text(errors="replace")
    if path.suffix == ".opendj-mapping":
        cat = json.loads(text).get("controller", {}).get("category")
    else:
        found = CATEGORY_ATTR.search(text)
        cat = found and found.group(1)
    if cat and cat not in CATEGORIES:
        print(f"gear: {path.name}: unknown category {cat!r}", file=sys.stderr)
        cat = None
    return cat or guess(name)


def main():
    root, dist = Path(sys.argv[1]), Path(sys.argv[2])
    controllers = root / "res/controllers"
    docs = root / "website/docs"
    figures = docs / "src/content/docs/controllers/figures"
    photos = docs / "photos"
    out = dist / "gear"
    (out / "photos").mkdir(parents=True, exist_ok=True)
    (out / "drawings").mkdir(exist_ok=True)
    # The official mapping files and Controller Editor layouts, for the
    # community mapping pages' "changes" list and picture.
    (out / "official").mkdir(exist_ok=True)
    (out / "layouts").mkdir(exist_ok=True)
    layouts = {}
    for f in sorted((root / "crates/controllers/layouts").glob("*.json")):
        lay = json.loads(f.read_text())
        for name in [lay.get("file")] + lay.get("also", []):
            if name:
                layouts.setdefault(name, lay)

    support = json.loads((root / "crates/controllers/support.json").read_text())["controllers"]
    status = {c["file"]: c["status"] for c in support if c["file"]}
    featured = {c["file"]: c["featured"] for c in support if c.get("featured") and c["file"]}

    mappings = []
    for path in sorted(list(controllers.glob("*.midi.xml")) + list(controllers.glob("*.hid.xml"))):
        try:
            mappings.append(Mapping(path, None))
        except Exception as e:  # a broken XML file is skipped by the docs too
            print(f"gear: skipping {path.name}: {e}", file=sys.stderr)
    mappings += [OwnMapping(p) for p in sorted(controllers.glob("*.opendj-mapping"))]

    entries = []
    for m in mappings:
        s = slug(m.path)
        brand, model = brand_and_model(m.name)
        pic = drawing = ""
        if (figures / f"{s}.svg").exists():
            svg = TEXT.sub("", BADGE.sub("", (figures / f"{s}.svg").read_text()))
            (out / "drawings" / f"{s}.svg").write_text(svg)
            pic = drawing = f"/gear/drawings/{s}.svg"
        if (photos / f"{s}.webp").exists():
            shutil.copyfile(photos / f"{s}.webp", out / "photos" / f"{s}.webp")
            pic = f"/gear/photos/{s}.webp"
        official = ""
        if not m.hid:
            suffix = ".midi.xml" if m.path.name.endswith(".midi.xml") else ".opendj-mapping"
            official = f"/gear/official/{s}{suffix}"
            shutil.copyfile(m.path, out / "official" / f"{s}{suffix}")
        layout = ""
        if m.path.name in layouts:
            lay = layouts[m.path.name]
            keep = ("label", "round", "x", "y", "w", "h", "midi")
            small = {"width": lay["width"], "height": lay["height"],
                     "controls": [{k: c[k] for k in keep if k in c} for c in lay["controls"]]}
            (out / "layouts" / f"{s}.json").write_text(json.dumps(small, separators=(",", ":")))
            layout = f"/gear/layouts/{s}.json"
        entries.append({
            "slug": s, "official": official, "layout": layout, "drawing": drawing,
            "name": model, "brand": brand, "status": status.get(m.path.name, "community"),
            "type": category(m.path, m.name), "hid": m.hid, "page": f"/docs/controllers/{s}.html",
            "pic": pic, "guide": (figures / f"{s}.svg").exists(),
            "featured": featured.get(m.path.name, ""),
        })
    for c in support:
        if c["file"]:
            continue
        brand, model = brand_and_model(c["name"])
        entries.append({"slug": slug(Path(c["name"])), "official": "", "layout": "",
                        "name": model, "brand": brand, "status": "planned",
                        "type": c.get("category") or guess(c["name"]),
                        "hid": False, "page": "", "pic": "", "guide": False, "featured": ""})

    # Hardware synths openDJ plays as an instrument deck source.
    for f in sorted((root / "crates/studio-engine/synths").glob("*.json")):
        p = json.loads(f.read_text())
        entries.append({"slug": slug(Path(f"{p['maker']} {p['name']}")), "official": "", "layout": "",
                        "name": p["name"], "brand": p["maker"], "status": "beta", "type": "synths",
                        "hid": False, "page": "", "pic": "", "guide": False, "featured": ""})

    (out / "gear.json").write_text(json.dumps(entries, separators=(",", ":"), ensure_ascii=False))
    # openDJ's version, for marking community mappings not checked lately.
    version = re.search(r'^version = "([^"]+)"', (root / "Cargo.toml").read_text(), re.M).group(1)
    (out / "version.json").write_text(json.dumps({"version": version.split("-")[0]}))
    print(f"gear: {len(entries)} controllers, {sum(bool(e['pic']) for e in entries)} with a picture")


if __name__ == "__main__":
    main()
