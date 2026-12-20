#!/usr/bin/env python3
"""Writes dist/sitemap.xml (the landing pages) and dist/robots.txt.

The docs build their own sitemap (Starlight, because docs/astro.config sets
`site`); robots.txt lists it too when it is there, so search engines find
every page of opendj.app. Run after the other build steps: python3 tools/sitemap.py dist
"""
import sys
from pathlib import Path

SITE = "https://opendj.app"
SKIP = {"stats", "privacy"}  # pages with no search value


def main(dist: Path) -> None:
    urls = []
    for page in sorted(dist.rglob("index.html")):
        rel = page.parent.relative_to(dist)
        parts = rel.parts
        if parts and (parts[0] in ("docs", "assets") or parts[0] in SKIP):
            continue
        path = "/" if not parts else "/" + "/".join(parts) + "/"
        urls.append(SITE + path)
    body = "".join(f"  <url><loc>{u}</loc></url>\n" for u in urls)
    (dist / "sitemap.xml").write_text(
        '<?xml version="1.0" encoding="UTF-8"?>\n'
        '<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">\n'
        f"{body}</urlset>\n"
    )
    lines = ["User-agent: *", "Allow: /", "", f"Sitemap: {SITE}/sitemap.xml"]
    for name in ("sitemap-index.xml", "sitemap-0.xml"):
        if (dist / "docs" / name).exists():
            lines.append(f"Sitemap: {SITE}/docs/{name}")
            break
    (dist / "robots.txt").write_text("\n".join(lines) + "\n")
    print(f"sitemap.xml: {len(urls)} pages")


if __name__ == "__main__":
    main(Path(sys.argv[1] if len(sys.argv) > 1 else "dist"))
