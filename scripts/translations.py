#!/usr/bin/env python3
"""openDJ's translation files, kept in step with the source.

The interface's English text lives in the code: `@tr("…")` in the .slint
files under crates/app/ui and `tr!("…")`, `tr_in!("ctx", "…")` and
`trn!("one", "many", n)` in the app's Rust. Each language is one gettext
file, crates/app/translations/<lang>/LC_MESSAGES/opendj-ui.po.

    scripts/translations.py extract   write the template (opendj-ui.pot) from
                                      the source and bring every language
                                      file in step with it: new lines added
                                      empty, lines gone from the source
                                      dropped, translations kept (a reworded
                                      line keeps its translation, marked
                                      fuzzy). Run it before translating and
                                      before a release
    scripts/translations.py check     fail if a language file does not parse
                                      or a translation's {} holes differ from
                                      its English; print how much of each
                                      language is translated and how many
                                      lines are new since the last extract
                                      (never a failure: a pull request that
                                      adds text need not touch these files)
    scripts/translations.py check --release
                                      as check, and fail when the template is
                                      behind the source: for release prep
    scripts/translations.py pseudo    write the pseudo-language "xx": every
                                      line accented and about 30% longer, for
                                      finding labels that clip. Not committed;
                                      run the app with OPENDJ_LANG=xx
    scripts/translations.py new LANG "Name"
                                      start a language (LANG as in es, pt_BR;
                                      Name as the language calls itself)
"""

import difflib
import os
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
APP = ROOT / "crates" / "app"
DIR = APP / "translations"
DOMAIN = "opendj-ui"
TEMPLATE = DIR / f"{DOMAIN}.pot"
PSEUDO = "xx"
# Where the marked text is read from.
SLINT_DIRS = [APP / "ui"]
RUST_DIRS = [APP / "src"]


# ---- reading the source ----------------------------------------------------

ESCAPES = {"n": "\n", "t": "\t", "r": "\r", "0": "\0"}


def read_string(text, i, where):
    """The string literal starting at text[i] == '"': (value, index after)."""
    assert text[i] == '"'
    out = []
    i += 1
    while True:
        if i >= len(text):
            sys.exit(f"{where}: a string with no closing quote")
        c = text[i]
        if c == '"':
            return "".join(out), i + 1
        if c == "\\":
            n = text[i + 1]
            if n == "\n":
                # Rust: a backslash at the end of a line joins the next one,
                # dropping its leading white space.
                i += 2
                while text[i] in " \t\n\r":
                    i += 1
                continue
            out.append(ESCAPES.get(n, n))
            i += 2
            continue
        out.append(c)
        i += 1


def skip_space(text, i):
    while i < len(text) and text[i] in " \t\r\n":
        i += 1
    return i


def line_of(text, i):
    return text.count("\n", 0, i) + 1


def strip_comments(text):
    """The source with // and /* */ comments blanked (lengths kept), so a
    commented-out line is not collected. Strings are left alone."""
    out = list(text)
    i = 0
    n = len(text)
    while i < n:
        c = text[i]
        if c == '"':
            i += 1
            while i < n and text[i] != '"':
                i += 2 if text[i] == "\\" else 1
            i += 1
        elif text.startswith("//", i):
            j = text.find("\n", i)
            j = n if j < 0 else j
            out[i:j] = " " * (j - i)
            i = j
        elif text.startswith("/*", i):
            j = text.find("*/", i)
            j = n if j < 0 else j + 2
            out[i:j] = [ch if ch == "\n" else " " for ch in text[i:j]]
            i = j
        elif c == "'" and text[i + 1 : i + 2] != "" and re.match(r"'(\\.|[^\\'])'", text[i:]):
            # A Rust char literal such as '"'.
            i += re.match(r"'(\\.|[^\\'])'", text[i:]).end()
        else:
            i += 1
    return "".join(out)


def slint_messages(path):
    """(context, msgid, plural) for each @tr(…) in a .slint file."""
    text = strip_comments(path.read_text(encoding="utf-8"))
    found = []
    for m in re.finditer(r"@tr\s*\(", text):
        where = f"{path.relative_to(ROOT)}:{line_of(text, m.start())}"
        i = skip_space(text, m.end())
        if text[i] != '"':
            sys.exit(f"{where}: @tr( must start with a string")
        first, i = read_string(text, i, where)
        context, msgid, plural = "", first, ""
        i = skip_space(text, i)
        if text.startswith("=>", i):
            i = skip_space(text, i + 2)
            context = first
            msgid, i = read_string(text, i, where)
            i = skip_space(text, i)
        if text[i] == "|":
            i = skip_space(text, i + 1)
            plural, i = read_string(text, i, where)
        found.append((context, msgid, plural))
    return found


RUST_MACRO = re.compile(r"\b(tr|tr_str|tr_static|tr_static_in|tr_in|trn)!\s*\(")


def rust_messages(path):
    """(context, msgid, plural) for each tr!, tr_in! and trn! in a Rust file."""
    raw = path.read_text(encoding="utf-8")
    if not RUST_MACRO.search(raw):
        return []
    text = strip_comments(raw)
    found = []
    for m in RUST_MACRO.finditer(text):
        where = f"{path.relative_to(ROOT)}:{line_of(text, m.start())}"
        i = skip_space(text, m.end())
        if text[i] == "$":
            continue  # the macros' own definitions
        if text[i] != '"':
            sys.exit(f"{where}: {m.group(1)}! takes a plain string literal first")
        first, i = read_string(text, i, where)
        if m.group(1) in ("tr", "tr_str", "tr_static"):
            found.append(("", first, ""))
            continue
        i = skip_space(text, i)
        if text[i] != ",":
            sys.exit(f"{where}: {m.group(1)}! takes two string literals")
        i = skip_space(text, i + 1)
        second, i = read_string(text, i, where)
        found.append((first, second, "") if m.group(1) in ("tr_in", "tr_static_in") else ("", first, second))
    return found


def source_messages():
    """Every marked line once, in a steady order: {(context, msgid): (plural,
    [files])}."""
    messages = {}
    files = []
    for d in SLINT_DIRS:
        files += [(p, slint_messages) for p in sorted(d.rglob("*.slint"))]
    for d in RUST_DIRS:
        files += [(p, rust_messages) for p in sorted(d.rglob("*.rs"))]
    for path, read in files:
        rel = path.relative_to(ROOT).as_posix()
        for context, msgid, plural in read(path):
            if not msgid:
                sys.exit(f"{rel}: an empty string is marked for translation")
            old = messages.setdefault((context, msgid), [plural, []])
            if old[0] != plural:
                if old[0] and plural:
                    sys.exit(f"{rel}: {msgid!r} has two different plurals")
                old[0] = old[0] or plural
            if rel not in old[1]:
                old[1].append(rel)
    return messages


# ---- .po files -------------------------------------------------------------


class Entry:
    def __init__(self):
        self.comments = []  # translator comments ("# …")
        self.refs = []
        self.fuzzy = False
        self.context = ""
        self.msgid = ""
        self.plural = ""
        self.strings = []
        self.line = 0

    def key(self):
        return (self.context, self.msgid)

    def translated(self):
        return not self.fuzzy and bool(self.strings) and all(self.strings)


def unquote(s, where):
    s = s.strip()
    if len(s) < 2 or s[0] != '"' or s[-1] != '"':
        raise ValueError(f"{where}: expected a quoted string")
    value, end = read_string(s, 0, where)
    if end != len(s):
        raise ValueError(f"{where}: text after the closing quote")
    return value


def parse_po(path):
    """(header text, [Entry]) of a .po file. Raises ValueError naming the line."""
    header = ""
    entries = []
    e = Entry()
    field = None

    def finish():
        nonlocal e, header
        if field is not None:
            if e.msgid == "" and e.context == "":
                header = e.strings[0] if e.strings else ""
            else:
                entries.append(e)
        e = Entry()

    for n, raw in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
        where = f"{path.relative_to(ROOT)}:{n}"
        line = raw.strip()
        if not line:
            finish()
            field = None
            continue
        if line.startswith("#"):
            if line.startswith("#~"):
                continue
            if field is not None and field.startswith("str"):
                finish()
                field = None
            if line.startswith("#,"):
                e.fuzzy = e.fuzzy or "fuzzy" in [f.strip() for f in line[2:].split(",")]
            elif line.startswith("#:"):
                e.refs += line[2:].split()
            elif line.startswith("# ") or line == "#":
                e.comments.append(line)
            continue
        if line.startswith('"'):
            more = unquote(line, where)
            if field == "ctx":
                e.context += more
            elif field == "id":
                e.msgid += more
            elif field == "plural":
                e.plural += more
            elif field is not None:
                e.strings[-1] += more
            else:
                raise ValueError(f"{where}: a string before any msgid")
            continue
        keyword, _, rest = line.partition(" ")
        if keyword in ("msgctxt", "msgid") and field is not None and field.startswith("str"):
            finish()
            field = None
        value = unquote(rest, where)
        if keyword == "msgctxt":
            e.context, field = value, "ctx"
        elif keyword == "msgid":
            e.msgid, e.line, field = value, n, "id"
        elif keyword == "msgid_plural":
            e.plural, field = value, "plural"
        elif keyword == "msgstr" or re.fullmatch(r"msgstr\[\d+\]", keyword):
            e.strings.append(value)
            field = "str"
        else:
            raise ValueError(f"{where}: not a msgctxt, msgid or msgstr line")
    finish()
    return header, entries


def quote(s):
    s = s.replace("\\", "\\\\").replace('"', '\\"').replace("\t", "\\t")
    parts = s.split("\n")
    lines = [p + "\\n" for p in parts[:-1]] + ([parts[-1]] if parts[-1] else [])
    if len(lines) <= 1:
        return '"' + (lines[0] if lines else "") + '"'
    return '""\n' + "\n".join('"' + l + '"' for l in lines)


def format_po(preamble, header, entries):
    out = [preamble.rstrip("\n")] if preamble.strip() else []
    out += ['msgid ""', "msgstr " + quote(header), ""]
    for e in entries:
        out += e.comments
        out += [f"#: {r}" for r in e.refs]
        if e.fuzzy:
            out.append("#, fuzzy")
        if e.context:
            out.append("msgctxt " + quote(e.context))
        out.append("msgid " + quote(e.msgid))
        if e.plural:
            out.append("msgid_plural " + quote(e.plural))
            for i, s in enumerate(e.strings or ["", ""]):
                out.append(f"msgstr[{i}] " + quote(s))
        else:
            out.append("msgstr " + quote(e.strings[0] if e.strings else ""))
        out.append("")
    return "\n".join(out)


def write_po(path, preamble, header, entries):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(format_po(preamble, header, entries), encoding="utf-8")


def preamble_of(path):
    """The comment lines above a file's header."""
    lines = []
    for line in path.read_text(encoding="utf-8").splitlines():
        if not line.startswith("#"):
            break
        lines.append(line)
    return "\n".join(lines)


def nplurals(header):
    m = re.search(r"nplurals\s*=\s*(\d+)", header)
    return int(m.group(1)) if m else 2


POT_PREAMBLE = """\
# openDJ's interface text, for translators.
# Generated by scripts/translations.py extract: do not edit by hand.
# To start a language: scripts/translations.py new <lang> "<its name>"."""

POT_HEADER = (
    "Project-Id-Version: openDJ\n"
    "MIME-Version: 1.0\n"
    "Content-Type: text/plain; charset=UTF-8\n"
    "Content-Transfer-Encoding: 8bit\n"
)


def template_entries(messages):
    entries = []
    for (context, msgid), (plural, files) in messages.items():
        e = Entry()
        e.context, e.msgid, e.plural, e.refs = context, msgid, plural, files
        e.strings = ["", ""] if plural else [""]
        entries.append(e)
    return entries


def merged(path, messages):
    """A language file's entries brought in step with the source."""
    header, old = parse_po(path)
    by_key = {e.key(): e for e in old}
    forms = nplurals(header)
    entries = []
    for t in template_entries(messages):
        e = by_key.get(t.key())
        if e is not None:
            t.comments, t.fuzzy = e.comments, e.fuzzy
            if bool(e.plural) == bool(t.plural):
                t.strings = e.strings
        if t.plural:
            t.strings = (t.strings + [""] * forms)[:forms]
        entries.append(t)
    carry_reworded(old, entries, set(messages))
    return header, entries


def carry_reworded(old, entries, current):
    """Keeps a translation whose English was reworded: the nearest new line
    without one takes it, marked fuzzy for a translator to confirm, so a
    fixed typo in the English doesn't throw the translation away."""
    dropped = {e.msgid: e for e in old if e.key() not in current and e.translated()}
    for t in entries:
        if not dropped:
            return
        if any(t.strings):
            continue
        near = difflib.get_close_matches(t.msgid, list(dropped), n=1, cutoff=0.75)
        if not near:
            continue
        e = dropped.pop(near[0])
        if bool(e.plural) == bool(t.plural) and len(e.strings) == len(t.strings):
            t.strings, t.comments, t.fuzzy = e.strings, e.comments, True


def language_files():
    return sorted(
        p
        for p in DIR.glob(f"*/LC_MESSAGES/{DOMAIN}.po")
        if p.parent.parent.name != PSEUDO
    )


# ---- commands --------------------------------------------------------------


def extract():
    messages = source_messages()
    write_po(TEMPLATE, POT_PREAMBLE, POT_HEADER, template_entries(messages))
    for path in language_files():
        header, entries = merged(path, messages)
        write_po(path, preamble_of(path), header, entries)
    print(f"{len(messages)} lines in {TEMPLATE.relative_to(ROOT)}")


HOLE = re.compile(r"\{\{|\}\}|\{([^{}]*)\}")


def holes(s):
    return [m.group(1) for m in HOLE.finditer(s) if m.group(1) is not None]


def holes_match(english, translation):
    """Whether a translation fills the same holes: the same named ones, and
    as many {} ones, or numbered ones ({0}, {1}) within range in their place."""
    want, got = holes(english), holes(translation)
    named = lambda hs: sorted(h for h in hs if h and not h.isdigit())
    if named(want) != named(got):
        return False
    plain = [h for h in want if h == "" or h.isdigit()]
    got_plain = [h for h in got if h == ""]
    got_numbered = [int(h) for h in got if h.isdigit()]
    if got_numbered and not got_plain:
        return all(i < len(plain) for i in got_numbered)
    return len(got_plain) + len(got_numbered) == len(plain)


def check(release=False):
    failures = []
    summary = []
    messages = source_messages()
    try:
        known = {e.key() for e in parse_po(TEMPLATE)[1]}
    except (OSError, ValueError) as e:
        failures.append(f"{TEMPLATE.relative_to(ROOT)}: {e}")
        known = set()
    new, gone = len(set(messages) - known), len(known - set(messages))
    if new or gone:
        stale = (
            f"template: {new} new lines and {gone} gone since the last "
            "scripts/translations.py extract"
        )
        # A pull request may leave the template behind, so two of them don't
        # collide on it; a release may not, or Settings would call a
        # language complete that isn't.
        (failures if release else summary).append(stale)
    for path in language_files():
        rel = path.relative_to(ROOT)
        lang = path.parent.parent.name
        try:
            header, entries = parse_po(path)
        except ValueError as e:
            failures.append(str(e))
            continue
        if "X-Language-Name:" not in header:
            failures.append(f"{rel}: the header has no X-Language-Name (the language's own name)")
        for e in entries:
            if not e.translated():
                continue
            english = [e.msgid] + ([e.plural] if e.plural else [])
            for i, s in enumerate(e.strings):
                # Plural forms past the first follow the English plural.
                if not holes_match(english[min(i, len(english) - 1)], s):
                    failures.append(
                        f"{rel}:{e.line}: the {{}} holes of {s!r} differ from {e.msgid!r}"
                    )
        done = sum(1 for e in entries if e.translated() and e.key() in messages)
        fuzzy = sum(1 for e in entries if e.fuzzy)
        total = max(len(messages), 1)
        line = f"{lang}: {done} of {len(messages)} lines translated ({100 * done // total}%)"
        if fuzzy:
            line += f", {fuzzy} marked fuzzy"
        summary.append(line)
    print("\n".join(summary))
    step_summary = os.environ.get("GITHUB_STEP_SUMMARY")
    if step_summary:
        with open(step_summary, "a", encoding="utf-8") as f:
            f.write("### Translations\n\n" + "\n".join(f"- {s}" for s in summary) + "\n")
    if failures:
        print("\n".join(failures), file=sys.stderr)
        sys.exit(1)


ACCENTS = str.maketrans("aeiouyAEIOUYcnCN", "áéíóúýÁÉÍÓÚÝçñÇÑ")


def stretched(s):
    """`s` accented and about 30% longer, its {} holes left alone."""
    parts = []
    last = 0
    letters = 0
    for m in HOLE.finditer(s):
        plain = s[last : m.start()]
        letters += len(plain)
        parts.append(plain.translate(ACCENTS))
        parts.append(m.group(0))
        last = m.end()
    plain = s[last:]
    letters += len(plain)
    parts.append(plain.translate(ACCENTS))
    pad = "~" * max(1, round(letters * 0.3)) if letters else ""
    body = "".join(parts)
    # Padding goes before a trailing newline.
    tail = "\n" if body.endswith("\n") else ""
    return body[: len(body) - len(tail)] + pad + tail


def pseudo():
    messages = source_messages()
    entries = template_entries(messages)
    for e in entries:
        e.strings = [stretched(e.msgid)] + ([stretched(e.plural)] if e.plural else [])
    header = POT_HEADER + (
        f"Language: {PSEUDO}\n"
        "Plural-Forms: nplurals=2; plural=(n != 1);\n"
        "X-Language-Name: Pseudo (fit check)\n"
    )
    path = DIR / PSEUDO / "LC_MESSAGES" / f"{DOMAIN}.po"
    write_po(path, "# Pseudo-language for finding clipped labels. Not committed.", header, entries)
    print(f"wrote {path.relative_to(ROOT)}; build, then run with OPENDJ_LANG={PSEUDO}")


def new(lang, name):
    if not re.fullmatch(r"[a-z]{2,3}(_[A-Z]{2})?", lang):
        sys.exit('LANG is a language code such as "es" or "pt_BR"')
    path = DIR / lang / "LC_MESSAGES" / f"{DOMAIN}.po"
    if path.exists():
        sys.exit(f"{path.relative_to(ROOT)} already exists")
    header = POT_HEADER + (
        f"Language: {lang}\n"
        "Plural-Forms: nplurals=2; plural=(n != 1);\n"
        f"X-Language-Name: {name}\n"
        "X-Language-Status: beta\n"
    )
    preamble = (
        f"# {name} translation of openDJ.\n"
        "# Check Plural-Forms below for your language before translating plurals."
    )
    write_po(path, preamble, header, template_entries(source_messages()))
    print(f"wrote {path.relative_to(ROOT)}")


def main(argv):
    if argv[1:] == ["extract"]:
        extract()
    elif argv[1:] == ["check"]:
        check()
    elif argv[1:] == ["check", "--release"]:
        check(release=True)
    elif argv[1:] == ["pseudo"]:
        pseudo()
    elif len(argv) == 4 and argv[1] == "new":
        new(argv[2], argv[3])
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    main(sys.argv)
