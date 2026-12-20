#!/usr/bin/env python3
"""Compares waveform frame times from crates/waveform/examples/frame_bench.rs.

    waveform-bench-compare.py --base main1.json main2.json --head pr1.json pr2.json

Takes each layout's best median over the runs given (the runs alternate
between main and the pull request on one machine, so a busy moment hits
both), prints a table (also to $GITHUB_STEP_SUMMARY when set) and exits 1
if a layout draws more than --max-slower percent (default 15) slower than
on main.
"""

import argparse
import json
import os
import sys


def best(paths):
    out = {}
    for path in paths:
        with open(path) as f:
            for name, t in json.load(f).items():
                out[name] = min(out.get(name, float("inf")), t["median"])
    return out


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--base", nargs="+", required=True)
    ap.add_argument("--head", nargs="+", required=True)
    ap.add_argument("--max-slower", type=float, default=15.0)
    args = ap.parse_args()
    base, head = best(args.base), best(args.head)

    rows = ["| Layout | main | this PR | change |", "|---|---|---|---|"]
    failed = []
    for name, b in base.items():
        h = head.get(name)
        if h is None:
            rows.append(f"| {name} | {b:.1f} ms | (gone) | |")
            continue
        change = (h / b - 1.0) * 100.0
        mark = ""
        if change > args.max_slower:
            failed.append(name)
            mark = " ❌"
        rows.append(f"| {name} | {b:.1f} ms | {h:.1f} ms | {change:+.0f}%{mark} |")
    for name in head.keys() - base.keys():
        rows.append(f"| {name} | (new) | {head[name]:.1f} ms | |")

    text = "### Waveform frame time (lavapipe, median a frame)\n\n" + "\n".join(rows) + "\n"
    if failed:
        text += (
            f"\n{', '.join(failed)}: more than {args.max_slower:.0f}% slower than main. "
            "See crates/waveform/examples/frame_bench.rs.\n"
        )
    print(text)
    summary = os.environ.get("GITHUB_STEP_SUMMARY")
    if summary:
        with open(summary, "a") as f:
            f.write(text)
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
