---
title: Filtering tracks
---

Two things narrow the track list down: the **search box** and the
**filter bar**. They work together, on whatever list, crate, set or stage
is picked on the left, and **Save** keeps both as a [smart list](#smart-lists).

## The filter bar

The filter bar above the track list narrows it down with chips, as djay Pro
does. The **filter button** next to the search box shows or hides it. The
bar starts hidden, and the button lights up while any filter is on.

The bar starts with chips for **Grouping**, **Genre**, your first two tag
groups (see [Your tags](music.md#your-tags)), **BPM** and
**Key**. Click a chip to pick values:

- **Genre, Grouping, Artist, Album**: tick the values you want. Each one
  shows how many tracks of the list have it, and a search box at the top
  finds one in a long list.
- **Main genre** (add it with **+**): the parent genre of each track's
  genre, from the list of genres that comes with openDJ. Tick **House** to
  see Deep House, Tech House and every other kind of house at once, however
  they are spelled; the Genre chip then lists only those. A genre the list
  doesn't know has no main genre: see
  [Library Health › Tags](library-health.md#tags) to tidy those.
- **Tag groups** such as Mood: tick tags, and choose **Match Any** (a track
  needs one of them) or **Match All** (it needs all of them).
- **BPM**: type a range, **From** and **To**, or turn on **Near the playing
  track** to follow the tempo of what's playing, within a few percent.
- **Key**: tick keys, or turn on **Mixes with the playing track** to list
  only the keys that mix with it (see [Keys](decks.md#keys)).
- **Rating, Color, Year, Play Count, Date Added** are in **+**.

A chip that's on is lit and says what it picked. **Clear** in a chip empties
it, and **Clear** at the end of the bar empties them all.

**+** adds any other field to the bar for now. Turn on **Keep on the bar**
in a chip to pin it there for next time.

With **Near the playing track** or **Mixes with the playing track** on, the
list changes by itself when the next track starts: a quick way to find what
mixes next.

## Search

Type in the search box to find words in any field. Rest the pointer on the
box for a moment to see everything search understands:

| Search | Finds |
|---|---|
| `daft punk` | Both words, in any field |
| `artist:"daft punk"` | In one field: title, artist, album, genre, a tag group… |
| `mood:uplifting tag2:synth` | Your tag groups, by name or place |
| `title:=glue album:""` | The whole field; an empty field |
| `bpm:120-128 rating:>=4` | Numbers: `>`, `>=`, `<`, `<=` and ranges |
| `duration:>6m played:0` | Length; times played |
| `added:<7d added:>=2026-01-31` | Days or weeks ago, or a date |
| `~key:8A ~bpm:124` | Keys that mix with 8A; a tempo within 6% of 124 |
| `bpm:locked` `bpm:const` | A locked grid; one steady tempo all through |
| `directory:house` | In a folder with "house" in its path |
| `t:glue a:"daft punk"` | Short field names as in Mixxx (`a` `t` `al` `g` `cm` `lo` `dir` `k` `b` `r` `y`…) |
| `~deck` | Tracks that mix with the one playing |
| `color:red` | A track color |
| `crate:yoga crate:""` | In a crate with "yoga" in its name; in no crate |
| `stage:inbox` `stage:prep` `stage:playready` | A [stage](music.md#stages-inbox-in-prep-and-play-ready) |
| `energy:>=7` `setstage:peak` | [Energy and set stage](energy.md) (`stage:peak` works too) |
| `is:prepped` | Tracks with tags, rating, tempo and key |
| `is:duplicate is:missing is:nocover` | A [Library Health](library-health.md) check |
| `-genre:techno` | Leaves those out |
| `family:=House` | Every genre under House in openDJ's genre list: Deep House, Tech House… |
| `glue \| daft` | Either one |

The chips are searches too, so a chip and the same typed search always
find the same tracks.

## Smart lists

A smart list is a saved set of rules: it lists every track that fits them
and updates by itself as tracks come in or change. Its row in the tree has
a ✦ and how many tracks it has now; a green ✦ follows the playing track.

### Making one

- **Save**, beside the search box, asks for a name (it suggests one from
  the chips) and the folder to put it in, then saves the search and the
  chips as a smart list.
- **New Smart Playlist** on a folder's menu makes one inside it that looks
  only in that folder's lists. On a crate's menu, it makes one beside the
  crate that looks only in it.
- **+ › Smart Playlist** above Playlists starts from the whole library with
  the filter bar open.

Smart lists go in any folder and move like other lists. Lists that used to
sit in the fixed **Smart Lists** group are now in an ordinary folder of
that name.

### Editing the rules

Click a smart list and its rules go on the filter bar, which reads
**Rules** instead of **Filter**. Each chip is one rule: click it to change
the values, or pick **Any of**, **All of** (tags) or **None of**, and
**In the last** or **Not in the last** for dates. Rating and Play Count take
a range. **+** adds a rule for any
field, and **Rules ▾** picks **Match All** (a track needs every rule) or **Match Any** (one is enough; the **In** scope always holds).
The list and its count follow each change as you make it.

- **In** comes first and says where the list looks: the whole library, the
  folder the smart list is in (it follows the list when you move it), or a
  stage. The **Crates** and **Playlists** chips narrow it to picked crates or
  lists.
- **Limit** keeps only so many tracks: the most played, least played,
  newest, highest rated, last played or a random pick (**Reshuffle** picks
  again).
- Anything the chips can't show stays as a **Search** chip of search text.

**Save** keeps the changes, **Save ▾ › Save as New Smart List…** makes
another one and leaves this one as it was, and **Revert** goes back. Leave
with changes unsaved and openDJ asks whether to save or discard them. What
you type in the search box only narrows what you see; it isn't saved.

The list's menu has **Duplicate**, **Make a Playlist** (the tracks it has
now, as an ordinary playlist) and **Edit as Search Text…** for the rules
as one search.

VirtualDJ's filter folders and rekordbox's intelligent playlists come in as
smart lists too.
