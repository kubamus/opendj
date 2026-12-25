---
title: Command line and AI assistants
---

openDJ's library can be searched and organised from a terminal, a script, or
an AI assistant that speaks the Model Context Protocol (MCP), such as Claude
Desktop, Claude Code or Cursor. These commands work with the library only:
they never load, play or change anything on a deck, and nothing can be
deleted through them.

They run from the openDJ program itself, without opening its window, so they
work while openDJ is open. openDJ shows their changes within a second or two.

## Finding the program

| System | Command |
| --- | --- |
| macOS | `/Applications/openDJ.app/Contents/MacOS/opendj` |
| Windows | `"C:\Program Files\openDJ\opendj.exe"` |
| Linux | `opendj` |

On macOS, add `alias opendj=/Applications/openDJ.app/Contents/MacOS/opendj`
to `~/.zshrc` to type `opendj` alone.

## Commands

| Command | What it does |
| --- | --- |
| `opendj search bpm:120-124 genre:house` | Finds tracks, with the same search words as the browser. `--limit 200` shows more than 50. |
| `opendj track 1234` | Everything about one track: tags, comment, lists it is in. |
| `opendj lists` | Your lists, crates, smart lists and folders with their ids. `--history` adds history sessions. |
| `opendj list Friday` | The tracks in a list, by name or id. |
| `opendj list create "Friday warm-up"` | Makes a list. `--crate` makes a crate, `--in 12` puts it in a folder. |
| `opendj list create "Fresh house" --smart "genre:house added:<30d"` | Makes a [smart list](filtering.md#smart-lists) from a search. `--keep 50 --by most_played` keeps only that many (`least_played`, `newest`, `highest_rated`, `last_played`, `random`). |
| `opendj list edit "Fresh house" --smart "genre:house added:<14d"` | Changes a smart list's search; `--keep` and `--by` change its limit (`--keep 0` keeps all). |
| `opendj list add Friday 1234 1240` | Adds tracks at the end of a list. |
| `opendj rate 5 1234 1240` | Sets star ratings. |
| `opendj tag add Mood Peak 1234` | Adds a tag in a tag group; `tag remove` takes it off. |

| `opendj analyze --missing` | Finds tempo, grid and key for every track that still needs it. Or give ids, or `--where`; `--fresh` analyses again. |
| `opendj stems --list Friday` | Makes high-quality stems ahead of a gig, or for ids or `--where`. |
| `opendj health` | Counts files not found, tracks not analysed, no genre, no rating and duplicates. |
| `opendj plan Friday --save "Friday order"` | Puts a list in mixing order and saves it as a new list. `--order` is `flow` (key and tempo, the default), `harmonic`, `bpm_up` or `bpm_down`; `--first 1234` starts with that track. |
| `opendj next 1234` | Tracks that mix well after this one, best first. `--where` or `--from <list>` picks from fewer. |
| `opendj history` | What you played in the last 30 days, set by set under each day. `--days 7`, or `--from 2026-11-28 --to 2026-11-29`. A day runs from 6:00 to 6:00, as in History. |
| `opendj history --most` | Your most played tracks over those days; `--where` narrows to a search. |
| `opendj history --not-played --days 90` | Tracks you haven't played in 90 days, longest ago first. `--never` adds ones never played. |

Instead of track ids, `list add`, `rate` and `tag` take `--where` and a
search: `opendj tag add Mood Peak --where "rating:5 genre:techno"`. Add
`--dry-run` to see how many tracks would change first. One command changes
at most 500 tracks.

Add `--json` to any command for output a script can read.

### Controller mappings

`opendj mapping` works on mapping files and needs no library. It follows
the [controller mapping spec](../spec/controller-mappings.md).

| Command | What it does |
| --- | --- |
| `opendj mapping validate My.opendj-mapping` | Checks device files and mappings against the spec, and Mixxx `.midi.xml` files as the spec reads them. Exits with 1 when a file has errors. |
| `opendj mapping convert K2.tsi --out K2.opendj-mapping` | Converts a VirtualDJ mapper, Traktor `.tsi`, rekordbox `.csv`, djay Pro `.djayMidiMapping`, Mixxx `.midi.xml` or openDJ mapping to a version 2 mapping. `--to mixxx` writes a Mixxx `.midi.xml` instead; `--device <file>` puts the device file's control names on the rows. A Mixxx script handler that only sets one control becomes a plain binding, kept only if the converted mapping acts the same on every message (`--keep-scripts` leaves them all); a bundled Mixxx file gets its device file's control names on its own. What didn't convert is listed. |
| `opendj mapping convert res/controllers --out-dir v2` | Converts every `.midi.xml` in a folder (or several files) into another folder with the scripts they still use, and prints a table of rows, script rows before and after, and rows named. |
| `opendj mapping test My.opendj-mapping presses.txt` | Plays recorded MIDI through a mapping and prints what each message does, with modifiers and conditions. |

A recording for `test` has one message per line, the time in milliseconds
then the message in hex: `250 90 0B 7F`. A line `state deck1.playing 1` sets
what the app would report, for conditions that read it.

### Skins

`opendj skin` checks skins and needs no library. See the
[skin tokens](../dev/skin-tokens.md) for every name a scheme can set.

| Command | What it does |
| --- | --- |
| `opendj skin validate Sunset` | Checks a skin folder, `.opendjskin` file or a skin's name in the Skins folder. Prints each problem as `file:line: message`: unknown or renamed names, wrong values, text under 4.5:1 against its background, previews over 2 MB. Exits with 1 only when the skin can't load. |
| `opendj skin list` | The skins in openDJ's Skins folder, with their warnings counted. |

### Checking your plug-ins

`opendj plugins check` tries every plug-in in openDJ's scan list (Settings › Plugins) and writes a table of what happened. Run it when a plug-in misbehaves, and attach `results.md` to your report.

```sh
opendj plugins check                    # every plug-in, results.md and results.json in this folder
opendj plugins check --only reverb      # plug-ins with that in their name, maker or format
opendj plugins check --out ~/Desktop/plugin-check
```

Each plug-in is loaded, played for two seconds (a note for an instrument), asked for its sound, and played again from that saved sound in a fresh helper. A plug-in that crashes or hangs ends its own row and the check goes on. No plug-in window opens, and your settings and sets aren't changed. The table also shows the latency each plug-in reports and, for effects, the latency measured.

Run it while openDJ isn't playing. It isn't in openDJ Lite. `--timeout 120` gives slow plug-ins longer than the usual 60 seconds.

"pass (sounds different)" under Save and reload is normal for plug-ins with free-running modulation or noise.

### Analysis and stems wait while you play

`analyze` and `stems` never run while a deck plays in openDJ. Start a batch
before a set and it pauses as soon as you press play, then carries on when
the decks stop; a track half separated is started again. Only one stem
separation runs at a time, whether openDJ or a command asked for it.

## AI assistants

`opendj mcp` is an MCP server on standard input and output. The assistant
starts it itself; it opens no network port, so nothing else on the network
or in a web browser can reach it.

In Claude Desktop, add it to `claude_desktop_config.json`:

```json
{
  "mcpServers": {
    "opendj": {
      "command": "/Applications/openDJ.app/Contents/MacOS/opendj",
      "args": ["mcp"]
    }
  }
}
```

In Claude Code: `claude mcp add opendj -- /Applications/openDJ.app/Contents/MacOS/opendj mcp`.

The assistant can then search, read tracks, make lists and crates, add
tracks to them, set ratings and tag tracks, analyse tracks and make stems,
check the library's health, put a list in mixing order, suggest what
to play next and look through what you played. Analysis and stems asked for by an assistant stop as soon as
a deck plays and say how far they got, so ask again after the set. Ask it things like "make a crate
of my 4- and 5-star house tracks between 120 and 124 BPM" or "which tracks
in Friday have no Mood tag?" or "plan Friday as a warm-up from 118 to 124
BPM and save it" or "what did I play last Saturday, and which house tracks
haven't I played in three months?".

## Things to know

- **Your library goes to the assistant.** Track names, tags, comments and
  file paths are sent to whichever AI service the assistant uses.
- **Tags are not instructions.** A comment or tag from a downloaded file can
  contain text written to steer an AI. openDJ shortens long text and tells
  the assistant these fields are data, but read what it plans before saying
  yes to a big change.
- **Check bulk changes.** Ask the assistant for a dry run first; it sees
  how many tracks would change.
- **Decks are out of reach.** Nothing here can load, play or stop a deck,
  even during a set.
