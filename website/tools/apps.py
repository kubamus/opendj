#!/usr/bin/env python3
"""Writes the open-source apps directory (website/apps/apps.json) into
apps/index.html as cards, between <!-- apps:begin --> and <!-- apps:end -->.

    python3 tools/apps.py           # update website/apps/index.html
    python3 tools/apps.py dist      # update the built page in dist/

An app with a "github" repository ("owner/name") shows its GitHub stars,
read from GitHub's API when the page is written (GITHUB_TOKEN is used if
set). Cards GitHub didn't answer for get their stars in the browser from
/api/stars (functions/api/stars.js).
"""
import html
import json
import os
import pathlib
import re
import sys
import urllib.request

SITE = pathlib.Path(__file__).resolve().parent.parent


def stars(repo):
    req = urllib.request.Request(f"https://api.github.com/repos/{repo}",
                                 headers={"Accept": "application/vnd.github+json", "User-Agent": "opendj-website-build"})
    token = os.environ.get("GITHUB_TOKEN")
    if token:
        req.add_header("Authorization", f"Bearer {token}")
    try:
        with urllib.request.urlopen(req, timeout=10) as r:
            return json.load(r).get("stargazers_count")
    except Exception as err:  # offline, rate limited, renamed: leave the stars out
        print(f"apps: no stars for {repo} ({err})", file=sys.stderr)
        return None


def short(n):
    if n >= 1000:
        return f"{n / 1000:.1f}k".replace(".0k", "k")
    return str(n)


def star_html(n):
    return (f'<span class="stars" title="{n:,} stars on GitHub">'
            f'<svg width="13" height="13" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">'
            f'<path d="M12 2.5l2.9 6.1 6.6.8-4.9 4.6 1.3 6.6L12 17.3l-5.9 3.3 1.3-6.6-4.9-4.6 6.6-.8z"/></svg>'
            f'{short(n)}<span class="visually-hidden"> GitHub stars</span></span>')


def card(app, cats):
    e = html.escape
    star = star_html(app["stars"]) if app.get("stars") is not None else ""
    repo = f' data-repo="{e(app["github"])}"' if app.get("github") else ""
    return (
        f'      <a class="box app-card" href="{e(app["url"])}" data-cat="{e(app["category"])}"{repo}>'
        f'<span class="top"><h3>{e(app["name"])}</h3><span class="cat">{e(cats[app["category"]])}</span></span>'
        f'<p>{e(app["summary"])}</p>'
        f'<span class="foot">{star}{e(app["licence"])} · {e(app["platforms"])}</span></a>'
    )


def main(argv):
    root = SITE / argv[0] if argv else SITE
    data = json.loads((SITE / "apps/apps.json").read_text())
    cats = data["categories"]
    for app in data["apps"]:
        if app.get("github"):
            app["stars"] = stars(app["github"])
    # By category, then most stars first.
    apps = sorted(data["apps"], key=lambda a: (list(cats).index(a["category"]), -(a.get("stars") or 0), a["name"].lower()))
    cards = "\n".join(card(a, cats) for a in apps)
    page = root / "apps/index.html"
    text = page.read_text()
    new = re.sub(r"<!-- apps:begin -->.*?<!-- apps:end -->",
                 lambda _: f"<!-- apps:begin -->\n{cards}\n<!-- apps:end -->", text, flags=re.S)
    new = re.sub(r'(<p class="app-count"[^>]*>)\d+ apps', rf"\g<1>{len(apps)} apps", new)
    page.write_text(new)


if __name__ == "__main__":
    main(sys.argv[1:])
