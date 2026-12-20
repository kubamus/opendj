#!/usr/bin/env python3
"""Keep the Icons global in step with crates/app/ui/icons (add-skin-assets).

Every `.svg` in crates/app/ui/icons is one icon, named by its file name
(`play.svg` is `Icons.play`). Writes, from that folder:
- crates/app/ui/icons.slint: the `Icons` global, an `in property <image>`
  per icon defaulting to its file (a skin's icon replaces it from Rust);
- crates/skin/src/icons.rs: the icon names in order, for skins, and the
  `set_icon!`/`get_icon!` macros that reach an icon by name;
- website/docs/src/content/docs/dev/skin-icons.md: the icon reference,
  every name with its picture;
- website/skins/icon-names.txt: the same list as plain text (name, size,
  one or full colour), for people and AI tools that can't see pictures.

Built-in icons are one colour, drawn white: places draw them with
`colorize` set to a Theme colour, so they follow the scheme.

`--check` only reports whether the files are up to date (exit 1 if not).
"""
import base64
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
ICONS = ROOT / "crates/app/ui/icons"
SLINT = ROOT / "crates/app/ui/icons.slint"
RUST = ROOT / "crates/skin/src/icons.rs"
REFERENCE = ROOT / "website/docs/src/content/docs/dev/skin-icons.md"
NAMES_TXT = ROOT / "website/skins/icon-names.txt"

# Colours a one-colour icon is drawn in; anything else makes it full colour.
WHITE = {"#fff", "#ffffff"}


def one_colour(svg: str) -> bool:
    return {c.lower() for c in re.findall(r"#[0-9a-fA-F]{3,8}\b", svg)} <= WHITE


def reference(names: list[str]) -> str:
    """The icon reference page: each icon on a dark tile, as in the app."""
    mono, full = [], []
    for n in names:
        svg = (ICONS / f"{n}.svg").read_text()
        data = base64.b64encode(svg.encode()).decode()
        size = re.search(r'<svg[^>]*\bwidth="([\d.]+)"[^>]*\bheight="([\d.]+)"', svg)
        px = f"<br>{size[1]} × {size[2]}" if size else ""
        tile = (f'<figure class="skin-icon"><img src="data:image/svg+xml;base64,{data}" alt="">'
                f"<figcaption><code>{n}</code>{px}</figcaption></figure>")
        (mono if one_colour(svg) else full).append(tile)
    lines = [
        "---",
        "title: Skin icons",
        "---",
        "",
        "<!-- Written by scripts/skin_icons.py from crates/app/ui/icons: do not edit. -->",
        "",
        "Every built-in icon, by the name a skin uses for its file in `icons/`",
        "(`icons/play.svg` replaces `play`). Names stay the same within a skin",
        "API version.",
        "",
        "A one-colour icon is drawn white and the app colours it with the",
        "token it uses in that place, so it follows the scheme: draw yours",
        "white too, on a transparent background. Full-colour icons are drawn",
        "as they are, and so is a skin's picture for one. Under each name is the size the app draws it at, in",
        "points; keep the same proportions.",
        "",
        f"## One colour ({len(mono)})",
        "",
        '<div class="skin-icons">',
        *mono,
        "</div>",
        "",
        f"## Full colour ({len(full)})",
        "",
        '<div class="skin-icons">',
        *full,
        "</div>",
        "",
    ]
    return "\n".join(lines)


def names_text(names: list[str]) -> str:
    """Every icon as one plain line: name, drawn size, one or full colour."""
    lines = [
        "# openDJ skin icon names (skin API 1). Written by scripts/skin_icons.py: do not edit.",
        "# A skin's icons/<name>.svg replaces the built-in icon <name>.",
        "# Columns: name, size the app draws it at (width x height, points), colour.",
        "# one-colour: draw it white (#fff) on transparent; the app colours it from the scheme.",
        "# full-colour: drawn as it is (logos).",
    ]
    for n in names:
        svg = (ICONS / f"{n}.svg").read_text()
        size = re.search(r'<svg[^>]*\bwidth="([\d.]+)"[^>]*\bheight="([\d.]+)"', svg)
        px = f"{size[1]}x{size[2]}" if size else "-"
        lines.append(f"{n}\t{px}\t{'one-colour' if one_colour(svg) else 'full-colour'}")
    return "\n".join(lines) + "\n"


def main() -> int:
    names = sorted(p.stem for p in ICONS.glob("*.svg"))
    slint = ["// Written by scripts/skin_icons.py from crates/app/ui/icons: do not edit.",
             "// Each icon by name; a skin's icons/<name>.svg replaces one from Rust.",
             "export global Icons {"]
    slint += [f'    in property <image> {n}: @image-url("icons/{n}.svg");' for n in names]
    slint += ["}", ""]
    rust = ["// Written by scripts/skin_icons.py from crates/app/ui/icons: do not edit.", "",
            "/// Every built-in icon's name, as in `Icons` (crates/app/ui/icons.slint).",
            "pub const ICON_NAMES: &[&str] = &["]
    rust += [f'    "{n}",' for n in names]
    rust += ["];", ""]
    # Setting and reading an icon by name on a window's Icons global.
    rust += ["/// Sets an icon by name on an `Icons` global; false for an unknown name.",
             "#[macro_export]",
             "macro_rules! set_icon {",
             "    ($icons:expr, $name:expr, $image:expr) => {{",
             "        let i = &$icons;",
             "        match $name {"]
    for n in names:
        rust += [f'            "{n}" => {{', f'                i.set_{n.replace("-", "_")}($image);',
                 "                true", "            }"]
    rust += ["            _ => false,", "        }", "    }};", "}", "",
             "/// An icon by name from an `Icons` global.",
             "#[macro_export]",
             "macro_rules! get_icon {",
             "    ($icons:expr, $name:expr) => {{",
             "        let i = &$icons;",
             "        match $name {"]
    rust += [f'            "{n}" => Some(i.get_{n.replace("-", "_")}()),' for n in names]
    rust += ["            _ => None,", "        }", "    }};", "}", ""]
    out = {SLINT: "\n".join(slint), RUST: "\n".join(rust), REFERENCE: reference(names),
           NAMES_TXT: names_text(names)}
    stale = [p for p, t in out.items() if not p.exists() or p.read_text() != t]
    if "--check" in sys.argv:
        for p in stale:
            print(f"{p.relative_to(ROOT)} is out of date: run scripts/skin_icons.py")
        return 1 if stale else 0
    for p in stale:
        p.write_text(out[p])
        print(f"wrote {p.relative_to(ROOT)}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
