---
title: Translating openDJ
---

openDJ's interface is written in English and can be shown in other
languages. Each language is one text file in the repository. Adding a
language, or fixing a line in one, needs no programming: you edit that
file and open a pull request.

Spanish is the first language and is being checked by native speakers in
[issue #1852](https://github.com/openwave-studio/opendj/issues/1852). If a
line reads wrong to you, a comment there with a screenshot and the wording
you'd use is as welcome as a pull request.

Brazilian Portuguese (`pt_BR`) is the second, checked the same way in
[issue #1959](https://github.com/openwave-studio/opendj/issues/1959).

## Where the text lives

| What | Where |
| --- | --- |
| A language | `crates/app/translations/<lang>/LC_MESSAGES/opendj-ui.po` |
| The words that stay in English, per language | `crates/app/translations/<lang>/GLOSSARY.md` |
| The template every language starts from | `crates/app/translations/opendj-ui.pot` |

`<lang>` is a language code such as `es`, or `pt_BR` when a country's
version differs enough to need its own file. The files are gettext `.po`
files, which any translation editor opens ([Poedit](https://poedit.net) is
free); a text editor works too. An entry looks like this:

```po
#: crates/app/ui/preferences.slint
msgid "No settings match."
msgstr "Ningún ajuste coincide."
```

`msgid` is the English and never changes; `msgstr` is yours. An empty
`msgstr` shows the English, so a half-finished language still works.

## Fix a line

1. Find the English text in the language's `.po` file.
2. Change its `msgstr` and open a pull request.

GitHub's pencil button on the file does both in the browser.

## Start a language

1. Run `scripts/translations.py new <lang> "<Name>"`, where the name is
   what the language calls itself: `scripts/translations.py new de "Deutsch"`.
   Without Python, copy `opendj-ui.pot` to
   `crates/app/translations/<lang>/LC_MESSAGES/opendj-ui.po` and add
   `Language`, `Plural-Forms`, `X-Language-Name` and `X-Language-Status: beta`
   lines to its header, as in the Spanish file. With the status line,
   Settings lists the language as "(beta)"; remove it once native speakers
   have checked the translation.
2. Check `Plural-Forms` in the header: it says how your language counts
   (the [gettext manual lists them](https://www.gnu.org/software/gettext/manual/html_node/Plural-forms.html)).
3. Copy the Spanish `GLOSSARY.md` and decide the same questions for your
   language before translating, so the same word is used everywhere.
4. Translate, and open a pull request. It doesn't have to be complete:
   under 80% translated, Settings lists the language as "(partial)".

Open an issue with the **New language** form first, so two people don't
start the same language and native speakers have a place to comment.

## Rules every language follows

- **DJ words stay in English**: Cue, Loop, Sync, BPM, Pads, Stems, Deck,
  FX, and others DJs say in English in your country. They are not marked
  for translation at all, so most never reach the file; for the ones that
  do, the glossary says what to keep.
- **Names are not translated**: controllers, effects, plugins, file
  formats, other apps.
- **Keep the holes.** `{}` and `{n}` stand for a value put in while the app
  runs (`"{} tracks"`). Keep each one in your line. When your language
  needs them in another order, number them from 0: `"{1} de {0}"`.
- **Keep it short.** Buttons and columns don't grow. If a word doesn't
  fit, pick a shorter one and leave the long explanation to the tooltip.
  The font is never made smaller for a language.
- **Plurals** have one `msgstr[n]` per form your language has.
- **Write for a DJ at a gig**: plain words, the informal form of address
  where your language has one, verbs on buttons as your language's other
  apps write them.

## Try it

Build openDJ ([Building from source](build.md)) and pick the language in
**Settings › Appearance › Theme › Language**, or start it with
`OPENDJ_LANG=<lang>` to override the setting once. The nightly build carries
every language merged to `main`.

`scripts/translations.py check` reads every language file and names lines
whose `{}` holes differ from the English; the same check runs on pull
requests. It also prints how much of each language is translated.

## For developers

Text on screen is marked where it is written: `@tr("…")` in the `.slint`
files and `tr!("…")` (from `opendj_i18n`) in the app's Rust. See "Text on
screen is marked for translation" in
[CONTRIBUTING.md](https://github.com/openwave-studio/opendj/blob/main/CONTRIBUTING.md#ui).

- `scripts/translations.py extract` collects the marked text into the
  template and brings every language file in step with it: new lines are
  added empty, lines no longer in the source are dropped, translations are
  kept. A line whose English was reworded keeps its translation, marked
  `#, fuzzy` until a translator confirms it (fuzzy lines show in English).
  It runs before a translation round and before a release; a pull request
  that adds text doesn't need to run it. Release prep runs
  `scripts/translations.py check --release`, which fails while the template
  is behind the source.
- `scripts/translations.py pseudo` writes a pseudo-language, `xx`, with
  every line accented and about 30% longer. Build and run with
  `OPENDJ_LANG=xx` to see which labels clip and which text isn't marked
  yet (anything still in plain English). The `xx` folder is not committed.
- Slint bundles the language files into the app when it is built
  (`crates/ui/build.rs`), and `crates/i18n` reads the same files for the
  text made in Rust, so there is nothing to install beside the app.
