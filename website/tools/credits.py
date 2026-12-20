#!/usr/bin/env python3
"""Writes the credits page (website/credits/index.html): the projects in
credits/credits.json as cards by group, and every crate in the workspace's
Cargo.lock as a list.

    python3 tools/credits.py           # update website/credits/index.html
    python3 tools/credits.py dist      # update the built page in dist/

Cards with a "github" repository show its GitHub stars, the same way as the
apps directory (see tools/apps.py).
"""
import html
import json
import pathlib
import re
import sys

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
from apps import SITE, star_html, stars  # noqa: E402

LOCK = SITE.parent / "Cargo.lock"


def card(item):
    e = html.escape
    star = star_html(item["stars"]) if item.get("stars") is not None else ""
    repo = f' data-repo="{e(item["github"])}"' if item.get("github") else ""
    return (f'      <a class="box app-card" href="{e(item["url"])}"{repo}>'
            f'<span class="top"><h3>{e(item["name"])}</h3></span>'
            f'<p>{e(item["use"])}</p>'
            f'<span class="foot">{star}{e(item["licence"])}</span></a>')


def crates():
    """(name, version) of every crates.io package in Cargo.lock."""
    out = set()
    for block in LOCK.read_text().split("[[package]]")[1:]:
        name = re.search(r'^name = "([^"]+)"', block, re.M)
        version = re.search(r'^version = "([^"]+)"', block, re.M)
        if name and 'source = "registry+' in block:
            out.add((name.group(1), version.group(1)))
    return sorted(out, key=lambda c: (c[0].lower(), c[1]))


def replace(text, tag, body):
    return re.sub(rf"<!-- {tag}:begin -->.*?<!-- {tag}:end -->",
                  lambda _: f"<!-- {tag}:begin -->\n{body}\n<!-- {tag}:end -->", text, flags=re.S)


def main(argv):
    root = SITE / argv[0] if argv else SITE
    data = json.loads((SITE / "credits/credits.json").read_text())
    toc, sections = [], []
    for group in data["groups"]:
        for item in group["items"]:
            if item.get("github"):
                item["stars"] = stars(item["github"])
        toc.append(f'      <a class="app-chip" href="#{group["id"]}">{html.escape(group["title"])}</a>')
        cards = "\n".join(card(i) for i in group["items"])
        sections.append(f'    <section class="sec credit-group" id="{group["id"]}">\n'
                        f'      <h2>{html.escape(group["title"])}</h2>\n'
                        f'      <div class="tile-grid cols-3">\n{cards}\n      </div>\n    </section>')
    toc.append('      <a class="app-chip" href="#crates">Every Rust crate</a>')
    listed = crates()
    items = "".join(f'<li><a href="https://crates.io/crates/{html.escape(n)}">{html.escape(n)}</a> <span>{html.escape(v)}</span></li>'
                    for n, v in listed)
    crate_html = (f'      <p class="sub">openDJ\'s code uses {len(listed)} crates from crates.io, '
                  f'counting their own dependencies and every system it builds for. Each one\'s licence is on its crates.io page.</p>\n'
                  f'      <details class="box crate-list"><summary>Show all {len(listed)}</summary><ul>{items}</ul></details>')
    page = root / "credits/index.html"
    text = page.read_text()
    text = replace(text, "credits-toc", "\n".join(toc))
    text = replace(text, "credits", "\n".join(sections))
    text = replace(text, "crates", crate_html)
    page.write_text(text)


if __name__ == "__main__":
    main(sys.argv[1:])
