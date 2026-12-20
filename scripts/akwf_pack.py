#!/usr/bin/env python3
"""Packs Adventure Kid Waveforms (AKWF, CC0) into the Wavetable device's tables.

Usage: scripts/akwf_pack.py <AKWF-FREE checkout>

Reads the main `AKWF/` folder only (never the folders named after other
products), picks up to 16 waves per table evenly through each folder, and
writes `crates/studio-engine/data/akwf.bin` (600 samples per wave, i16 LE)
and `crates/studio-engine/src/akwf_tables.rs` (names, categories, counts).
"""
import os
import struct
import sys
import wave

# (category, table name, AKWF folder). Order = the device's list.
TABLES = [
    ("Basics", "Saw", "bw_saw"),
    ("Basics", "Bright Saw", "bw_sawbright"),
    ("Basics", "Round Saw", "bw_sawrounded"),
    ("Basics", "Gap Saw", "bw_sawgap"),
    ("Basics", "Square", "bw_squ"),
    ("Basics", "Round Square", "bw_squrounded"),
    ("Basics", "Triangle", "bw_tri"),
    ("Basics", "Sine", "bw_sin"),
    ("Basics", "Perfect Waves", "bw_perfectwaves"),
    ("Basics", "Blended", "bw_blended"),
    ("Harmonics", "Sine Harmonics", "sinharm"),
    ("Harmonics", "Symmetric", "symetric"),
    ("Harmonics", "Linear", "linear"),
    ("Harmonics", "Overtones", "overtone"),
    ("Complex", "Hand Drawn", "hdrawn"),
    ("Complex", "Raw", "raw"),
    ("Complex", "FM", "fmsynth"),
    ("Complex", "Distorted", "distorted"),
    ("Complex", "Granular", "granular"),
    ("Complex", "Snippets", "snippets"),
    ("Complex", "Birds", "birds"),
    ("Vowels", "Voice", "hvoice"),
    ("Vowels", "Theremin", "theremin"),
    ("Retro", "Chip", "oscchip"),
    ("Retro", "Game", "vgame"),
    ("Retro", "Game Basic", "vgamebasic"),
    ("Retro", "Bit Reduced", "bitreduced"),
    ("Retro", "C604", "c604"),
    ("Instruments", "E-Piano", "epiano"),
    ("Instruments", "Piano", "piano"),
    ("Instruments", "Organ", "eorgan"),
    ("Instruments", "Clavinet", "clavinet"),
    ("Instruments", "Acoustic Guitar", "aguitar"),
    ("Instruments", "Electric Guitar", "eguitar"),
    ("Instruments", "Electric Bass", "ebass"),
    ("Instruments", "Double Bass", "dbass"),
    ("Instruments", "Cello", "cello"),
    ("Instruments", "Violin", "violin"),
    ("Instruments", "Flute", "flute"),
    ("Instruments", "Oboe", "oboe"),
    ("Instruments", "Clarinet", "clarinett"),
    ("Instruments", "Alto Sax", "altosax"),
    ("Instruments", "String Box", "stringbox"),
    ("Instruments", "Pluck", "pluckalgo"),
]
MAX_FRAMES = 16
LEN = 600


def pick(files):
    if len(files) <= MAX_FRAMES:
        return files
    step = (len(files) - 1) / (MAX_FRAMES - 1)
    return [files[round(i * step)] for i in range(MAX_FRAMES)]


def read(path):
    with wave.open(path) as w:
        assert w.getsampwidth() == 2, path
        ch = w.getnchannels()
        raw = w.readframes(w.getnframes())
    s = struct.unpack(f"<{len(raw) // 2}h", raw)[::ch]
    assert len(s) == LEN, (path, len(s))
    return s


def main():
    root = os.path.join(sys.argv[1], "AKWF")
    here = os.path.dirname(os.path.abspath(__file__))
    crate = os.path.join(here, "..", "crates", "studio-engine")
    data = bytearray()
    rows = []
    for cat, name, folder in TABLES:
        d = os.path.join(root, "AKWF_" + folder)
        files = sorted(f for f in os.listdir(d) if f.endswith(".wav"))
        chosen = pick(files)
        for f in chosen:
            data += struct.pack(f"<{LEN}h", *read(os.path.join(d, f)))
        rows.append((cat, name, folder, len(chosen)))
    with open(os.path.join(crate, "data", "akwf.bin"), "wb") as f:
        f.write(data)
    out = [
        "// Written by scripts/akwf_pack.py from Adventure Kid Waveforms (CC0).",
        "// Don't edit: run the script again.",
        "",
        "/// Each table: category, name, AKWF folder, waves.",
        "pub const TABLES: &[(&str, &str, &str, usize)] = &[",
    ]
    out += [f'    ("{c}", "{n}", "{f}", {k}),' for c, n, f, k in rows]
    out += ["];", "", "/// The tables as the Wave list shows them.", "pub const NAMES: &[&str] = &["]
    out += [f'    "{c} · {n}",' for c, n, _, _ in rows]
    out += ["];", ""]
    with open(os.path.join(crate, "src", "akwf_tables.rs"), "w") as f:
        f.write("\n".join(out))
    print(len(rows), "tables,", len(data), "bytes")


if __name__ == "__main__":
    main()
