-- The D1 database behind the community mapping directory (/api/mappings,
-- bound as MAPPINGS_DB; see functions/api/mappings/_lib.js).
-- Create it once: wrangler d1 execute opendj-mappings --remote --file=mappings-schema.sql
-- Times are ISO 8601 UTC text.

-- Signed-in people: only what GitHub shows publicly. No email.
CREATE TABLE IF NOT EXISTS users (
  id INTEGER PRIMARY KEY,          -- GitHub user id
  login TEXT NOT NULL,
  avatar TEXT NOT NULL DEFAULT '',
  role TEXT NOT NULL DEFAULT 'user', -- user | maintainer
  created TEXT NOT NULL,
  deleted INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS mappings (
  id INTEGER PRIMARY KEY,
  slug TEXT NOT NULL,
  name TEXT NOT NULL,
  controller TEXT NOT NULL,        -- the Gear page's slug
  controller_name TEXT NOT NULL,
  description TEXT NOT NULL DEFAULT '',
  author INTEGER REFERENCES users (id),
  based_on INTEGER REFERENCES mappings (id),
  status TEXT NOT NULL,            -- draft | review | published | hidden
  has_script INTEGER NOT NULL DEFAULT 0,
  latest INTEGER NOT NULL DEFAULT 1,
  downloads INTEGER NOT NULL DEFAULT 0,
  created TEXT NOT NULL,
  updated TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS mappings_controller ON mappings (controller, status);
CREATE INDEX IF NOT EXISTS mappings_author ON mappings (author);

-- Each upload; files live in the MAPPING_FILES bucket under file_key.
CREATE TABLE IF NOT EXISTS versions (
  id INTEGER PRIMARY KEY,
  mapping INTEGER NOT NULL REFERENCES mappings (id),
  number INTEGER NOT NULL,
  notes TEXT NOT NULL DEFAULT '',
  file_key TEXT NOT NULL,
  scripts TEXT NOT NULL DEFAULT '[]', -- JSON list of script file names
  opendj_version TEXT NOT NULL DEFAULT '',
  status TEXT NOT NULL,            -- review | published | hidden
  report TEXT NOT NULL,            -- the validator's issues, JSON
  created TEXT NOT NULL,
  UNIQUE (mapping, number)
);

CREATE TABLE IF NOT EXISTS ratings (
  mapping INTEGER NOT NULL REFERENCES mappings (id),
  user INTEGER NOT NULL REFERENCES users (id),
  stars INTEGER NOT NULL CHECK (stars BETWEEN 1 AND 5),
  updated TEXT NOT NULL,
  PRIMARY KEY (mapping, user)
);

-- "Works for me" reports, per version.
CREATE TABLE IF NOT EXISTS works (
  version INTEGER NOT NULL REFERENCES versions (id),
  user INTEGER NOT NULL REFERENCES users (id),
  works INTEGER NOT NULL,          -- 1 works, 0 doesn't
  opendj_version TEXT NOT NULL DEFAULT '',
  note TEXT NOT NULL DEFAULT '',
  created TEXT NOT NULL,
  PRIMARY KEY (version, user)
);

CREATE TABLE IF NOT EXISTS comments (
  id INTEGER PRIMARY KEY,
  mapping INTEGER NOT NULL REFERENCES mappings (id),
  version INTEGER,                 -- the version number it was written about
  parent INTEGER REFERENCES comments (id),
  user INTEGER REFERENCES users (id),
  body TEXT NOT NULL,
  hidden INTEGER NOT NULL DEFAULT 0,
  created TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS comments_mapping ON comments (mapping);

CREATE TABLE IF NOT EXISTS flags (
  id INTEGER PRIMARY KEY,
  kind TEXT NOT NULL,              -- mapping | comment
  target INTEGER NOT NULL,
  user INTEGER NOT NULL REFERENCES users (id),
  reason TEXT NOT NULL,
  resolved INTEGER NOT NULL DEFAULT 0,
  created TEXT NOT NULL,
  UNIQUE (kind, target, user)
);

CREATE TABLE IF NOT EXISTS follows (
  mapping INTEGER NOT NULL REFERENCES mappings (id),
  user INTEGER NOT NULL REFERENCES users (id),
  PRIMARY KEY (mapping, user)
);

-- Downloads per day, for Trending; mappings.downloads keeps the total.
CREATE TABLE IF NOT EXISTS downloads (
  mapping INTEGER NOT NULL REFERENCES mappings (id),
  day TEXT NOT NULL,
  count INTEGER NOT NULL,
  PRIMARY KEY (mapping, day)
);

-- Per-user daily limits (functions/api/mappings/_lib.js LIMITS).
CREATE TABLE IF NOT EXISTS limits (
  user INTEGER NOT NULL,
  day TEXT NOT NULL,
  kind TEXT NOT NULL,
  count INTEGER NOT NULL,
  PRIMARY KEY (user, day, kind)
);

-- The skin gallery (/api/skins, openspec change add-skin-gallery), in the
-- same database: sign-in, limits and flags are shared with the mappings.
-- Flags use kind 'skin' and 'skin_comment'.
CREATE TABLE IF NOT EXISTS skins (
  id INTEGER PRIMARY KEY,
  slug TEXT NOT NULL UNIQUE,
  skin_id TEXT NOT NULL UNIQUE,    -- the manifest's id
  name TEXT NOT NULL,
  description TEXT NOT NULL DEFAULT '',
  author INTEGER REFERENCES users (id),
  license TEXT NOT NULL,
  tags TEXT NOT NULL DEFAULT '[]', -- JSON list (SKIN_TAGS)
  look TEXT NOT NULL,              -- the latest version's schemes, JSON, for drawn previews
  status TEXT NOT NULL,            -- published | hidden
  latest INTEGER NOT NULL DEFAULT 1,
  version TEXT NOT NULL DEFAULT '',
  downloads INTEGER NOT NULL DEFAULT 0,
  created TEXT NOT NULL,
  updated TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS skins_author ON skins (author);

-- Each upload; the .opendjskin lives in the MAPPING_FILES bucket under file_key.
CREATE TABLE IF NOT EXISTS skin_versions (
  id INTEGER PRIMARY KEY,
  skin INTEGER NOT NULL REFERENCES skins (id),
  number INTEGER NOT NULL,
  version TEXT NOT NULL DEFAULT '', -- the manifest's version
  notes TEXT NOT NULL DEFAULT '',
  file_key TEXT NOT NULL,
  size INTEGER NOT NULL,
  report TEXT NOT NULL,            -- the checker's report, JSON
  created TEXT NOT NULL,
  UNIQUE (skin, number)
);

CREATE TABLE IF NOT EXISTS skin_ratings (
  skin INTEGER NOT NULL REFERENCES skins (id),
  user INTEGER NOT NULL REFERENCES users (id),
  stars INTEGER NOT NULL CHECK (stars BETWEEN 1 AND 5),
  updated TEXT NOT NULL,
  PRIMARY KEY (skin, user)
);

CREATE TABLE IF NOT EXISTS skin_comments (
  id INTEGER PRIMARY KEY,
  skin INTEGER NOT NULL REFERENCES skins (id),
  version INTEGER,
  parent INTEGER REFERENCES skin_comments (id),
  user INTEGER REFERENCES users (id),
  body TEXT NOT NULL,
  hidden INTEGER NOT NULL DEFAULT 0,
  created TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS skin_comments_skin ON skin_comments (skin);

CREATE TABLE IF NOT EXISTS skin_downloads (
  skin INTEGER NOT NULL REFERENCES skins (id),
  day TEXT NOT NULL,
  count INTEGER NOT NULL,
  PRIMARY KEY (skin, day)
);
