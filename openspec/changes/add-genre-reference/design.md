# Design

## The table file

`crates/library/src/genres.txt`, built into the app with `include_str!`. One genre per line:

```
House
	Deep House
	Garage House | US Garage | New York Garage
Drum & Bass | DnB | D&B | Drum n Bass
```

- A tab of indent per level; a line's parent is the nearest line above with less indent. A genre's **parent genre** is its top-level line (itself for a top-level genre).
- After `|`: other ways the genre is written. Only spellings that can mean nothing else are listed ("Garage", "Hardcore" and "Electronic" are genres of their own, never aliases).
- `#` starts a comment. Names are written the way DJs and stores write them ("Drum & Bass", "UK Garage").
- Tests hold the file to it: every key is unique across names and aliases, no empty names, depth steps by one.

## Keys

`genres::key` lower-cases, turns `&`, `+`, `'n'` and a lone `n` into "and", and drops everything but letters and digits, so "Drum & Bass", "drum and bass" and "Drum'n'Bass" share a key with no table entry. Aliases cover the rest ("DnB"). A genre's twin key is its table genre's key when known, else its own. Tag groups keep today's key (case, spaces, punctuation only).

## Where the code lives

All detection is in `crates/library/src/genres.rs` and takes `(name, tracks)` lists, so it is tested without the app build: twins, unknown genres with suggestions, combined genres and their parts. The app's `tag_health.rs` only renders. Placeholders reuse `health::says_nothing`'s list and near matches reuse the one-edit matcher in `query.rs`; a suggestion needs a key of five letters or more ("Trap" never suggests "Rap").

## Roll up shows what it does

Twins by meaning merge on the same Roll up button as today, so each name on the Spelled alike tab shows the spelling it would get ("DnB → Drum & Bass") before the button is pressed.

## Split

Split opens the existing clean-up review table (one row per track: old genre → new genre, and the tags added), so nothing is written before the DJ has seen it. The other genres are added to the picked group's tags, never replacing them. Groups that hold one tag per track are not offered. With no group picked the other genres are dropped, and the review rows say so. "R&B/Soul" is combined (R&B, then Soul): only a name the table knows whole is exempt. A combined genre with an unknown part is listed, and the unknown part is kept as written.

## Parent genres in searches

A new search term, `family:=House`: tracks whose genre's parent genre is House, by the table, including "House" itself. It is resolved when the search runs, so a saved smart list follows the table and the library as they change; nothing is frozen into a list of names. The matching lives in `crates/library/src/query.rs` with tests, so the command line and MCP get it too. This term is public syntax: the one choice here that is costly to change later.

On the filter bar it is a chip of its own, **Main genre**, in the core part of "+", not parent rows inside the Genre chip's list. A chip's picks are terms of one field, and a list mixing `family:=` and `genre:=` rows would need its own picking, counting and smart-list rules. The bar already links chips: with House picked on Main genre, the Genre chip counts only the tracks left, so it lists House's genres. The bar's default chips stay as they are.

## Where the names come from

Genre names and which genre is a kind of which are facts. The seed is the genre tree shipped with beets (MIT licence, credited in `NOTICE`), rearranged by hand. Names DJs use that it lacks were typed in from general knowledge of the genres; no store's or service's category list was copied.
