-- A small Serato DJ 5 library (`master.sqlite`, schema 203): the tables
-- and columns the importer reads, cut down from a real library's layout,
-- with made-up tracks.
CREATE TABLE location (id INTEGER PRIMARY KEY, path TEXT, uuid BLOB);
CREATE TABLE space (id INTEGER PRIMARY KEY, name TEXT NOT NULL);
CREATE TABLE asset (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    location_id INTEGER NOT NULL,
    portable_id TEXT NOT NULL DEFAULT '',
    type TEXT NOT NULL DEFAULT '',
    format TEXT NOT NULL DEFAULT '',
    artist TEXT NOT NULL DEFAULT '',
    color INTEGER,
    comments TEXT NOT NULL DEFAULT '',
    grouping TEXT NOT NULL DEFAULT '',
    remixer TEXT NOT NULL DEFAULT '',
    name TEXT NOT NULL DEFAULT '',
    album TEXT NOT NULL DEFAULT '',
    composer TEXT NOT NULL DEFAULT '',
    year TEXT NOT NULL DEFAULT '',
    genre TEXT NOT NULL DEFAULT '',
    key TEXT NOT NULL DEFAULT '',
    label TEXT NOT NULL DEFAULT '',
    rating REAL,
    bpm REAL,
    length_ms INTEGER,
    time_added INTEGER NOT NULL DEFAULT 0,
    part_of_set TEXT NOT NULL DEFAULT '',
    track_number TEXT NOT NULL DEFAULT '',
    is_missing INTEGER NOT NULL DEFAULT 0,
    is_beatgrid_locked INTEGER NOT NULL DEFAULT 0,
    dj_play_count INTEGER
);
CREATE TABLE space_asset (id INTEGER PRIMARY KEY, asset_id INTEGER NOT NULL, space_id INTEGER NOT NULL);
CREATE TABLE container (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    parent_id INTEGER DEFAULT NULL,
    name TEXT NOT NULL,
    type INTEGER DEFAULT 1,
    list_order INTEGER NOT NULL,
    space_id INTEGER DEFAULT NULL,
    portable_id TEXT NOT NULL DEFAULT ''
);
CREATE TABLE location_container (id INTEGER PRIMARY KEY, container_id INTEGER NOT NULL, location_id INTEGER NOT NULL);
CREATE TABLE container_asset (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    asset_id INTEGER NOT NULL,
    location_container_id INTEGER NOT NULL,
    space_asset_id INTEGER NOT NULL,
    list_order INTEGER NOT NULL
);
CREATE TABLE smart_crate_rules (container_id INTEGER NOT NULL PRIMARY KEY, version INTEGER NOT NULL, rules TEXT NOT NULL);
CREATE TABLE history_session (id INTEGER PRIMARY KEY AUTOINCREMENT, start_time INTEGER NOT NULL, end_time INTEGER, name TEXT);
CREATE TABLE history_entry (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    location_id INTEGER,
    portable_id TEXT NOT NULL DEFAULT '',
    type TEXT NOT NULL DEFAULT '',
    format TEXT NOT NULL DEFAULT '',
    artist TEXT NOT NULL DEFAULT '',
    color INTEGER,
    comments TEXT NOT NULL DEFAULT '',
    grouping TEXT NOT NULL DEFAULT '',
    remixer TEXT NOT NULL DEFAULT '',
    name TEXT NOT NULL DEFAULT '',
    album TEXT NOT NULL DEFAULT '',
    composer TEXT NOT NULL DEFAULT '',
    year TEXT NOT NULL DEFAULT '',
    genre TEXT NOT NULL DEFAULT '',
    key TEXT NOT NULL DEFAULT '',
    label TEXT NOT NULL DEFAULT '',
    rating REAL,
    bpm REAL,
    length_ms INTEGER,
    time_added INTEGER NOT NULL DEFAULT 0,
    track_number TEXT NOT NULL DEFAULT '',
    is_beatgrid_locked INTEGER NOT NULL DEFAULT 0,
    dj_play_count INTEGER,
    session_id INTEGER NOT NULL DEFAULT -1,
    asset_id INTEGER DEFAULT -1,
    start_time INTEGER NOT NULL DEFAULT 0,
    played INTEGER NOT NULL DEFAULT 0,
    deck TEXT NOT NULL DEFAULT ''
);

INSERT INTO location (id, path) VALUES (1, ''), (2, '');
INSERT INTO space (id, name) VALUES (5, 'Serato Library'), (8, 'Spotify'), (13, 'iTunes');

INSERT INTO asset (id, location_id, portable_id, type, format, artist, color, name, album, genre, key, rating, bpm, length_ms, time_added, track_number, dj_play_count, is_beatgrid_locked)
VALUES
    (1, 1, 'Users/dj/Music/a.mp3', 'audio', 'mp3', 'DJ A', 16751103, 'Drop It', 'LP', 'House', 'Am', 0.8, 124.0, 301500, 1700000000, '3/12', 7, 1),
    (2, 1, 'Users/dj/Music/b.flac', 'audio', 'flac', 'DJ B', 16777215, 'Second', '', '', 'C', NULL, NULL, 200000, 1700000100, '', NULL, 0),
    (3, 1, 'Users/other/c.mp3', 'audio', 'mp3', 'DJ C', NULL, 'Gone', '', '', '', NULL, NULL, NULL, 1700000200, '', NULL, 0),
    (4, 1, 'Library/Audio/Plug-Ins/x.component', 'plugin', '', '', NULL, 'Plugin', '', '', '', NULL, NULL, NULL, 0, '', NULL, 0),
    (5, 1, 'Users/dj/Music/Music/song.m4a', 'audio', 'm4a', 'Pop', NULL, 'From iTunes', '', '', '', NULL, NULL, NULL, 0, '', NULL, 0),
    (6, 2, 'streaming://spotify/4Bc7Bm', 'audio', 'streaming', 'GUAZU', NULL, 'Flor', '', '', '', NULL, NULL, 200000, 0, '', NULL, 0);
INSERT INTO space_asset (id, asset_id, space_id) VALUES (1, 1, 5), (2, 2, 5), (3, 3, 5), (4, 4, 5), (5, 5, 13), (6, 6, 8);

INSERT INTO container (id, parent_id, name, type, list_order, space_id) VALUES
    (0, NULL, 'root', 0, 0, NULL),
    (5, 0, 'Serato Library root', 0, 5, 5),
    (8, 0, 'Spotify root', 0, 8, 8),
    (10, 5, 'House', 1, 1, 5),
    (11, 10, 'Deep', 1, 1, 5),
    (12, 5, 'Warm up', 1, 2, 5),
    (13, 5, 'Smart', 1, 3, 5),
    (20, 8, 'A Spotify playlist', 18, 1, 8);
INSERT INTO smart_crate_rules VALUES (13, 1, '{"conjunction":"AND","rules":[{"attribute":"genre","operation":"CONTAINS","value":"House"}]}');
INSERT INTO location_container (id, container_id, location_id) VALUES (1, 10, 1), (2, 11, 1), (3, 12, 1), (4, 12, 2), (5, 13, 1), (6, 20, 2);
INSERT INTO container_asset (asset_id, location_container_id, space_asset_id, list_order) VALUES
    (2, 1, 2, 2), (1, 1, 1, 1),
    (1, 2, 1, 1),
    (2, 3, 2, 1), (6, 4, 6, 2),
    (1, 5, 1, 1),
    (6, 6, 6, 1);

INSERT INTO history_session (id, start_time, end_time, name) VALUES (1, 1795000000, 1795003600, '11/17/26'), (2, 1795250000, 1795253600, '11/20/26');
INSERT INTO history_entry (session_id, asset_id, location_id, portable_id, artist, name, start_time, played) VALUES
    (1, 1, 1, 'Users/dj/Music/a.mp3', 'DJ A', 'Drop It', 1795000010, 1),
    (1, -1, 2, 'streaming://spotify/4Bc7Bm', 'GUAZU', 'Flor', 1795000200, 1),
    (1, 2, 1, 'Users/dj/Music/b.flac', 'DJ B', 'Second', 1795000300, 0),
    (2, 2, 1, 'Users/dj/Music/b.flac', 'DJ B', 'Second', 1795250010, 1);
