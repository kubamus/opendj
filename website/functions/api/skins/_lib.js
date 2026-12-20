// Shared pieces of the skin gallery (openspec change add-skin-gallery). It
// lives beside the mapping directory and shares its sign-in, limits, bot
// check, flags and moderation (../mappings/_lib.js): the same MAPPINGS_DB
// database (the skin tables in mappings-schema.sql) and MAPPING_FILES
// bucket (under skins/).

import { HttpError, db } from "../mappings/_lib.js";

export const MAX_SKIN = 20 * 1024 * 1024;
export const MAX_DESCRIPTION = 500;
export const MAX_NOTES = 2000;
export const MAX_COMMENT = 2000;

// Tags a skin can carry. dark, light and high-contrast come from its
// schemes; the author picks the others.
export const SKIN_TAGS = ["studio", "dark", "light", "high-contrast", "daylight", "color-blind"];
export const AUTHOR_TAGS = ["daylight", "color-blind"];

// Open licences only: CC0, CC BY, CC BY-SA, GPL, MIT, OFL (fonts), as SPDX
// ids, alone or joined with AND / OR.
const LICENCES = [
  /^CC0-1\.0$/,
  /^CC-BY-(SA-)?[34]\.0$/,
  /^GPL-[23]\.0(-only|-or-later)?$/,
  /^MIT$/,
  /^OFL-1\.1$/,
];

export function openLicence(spdx) {
  const terms = String(spdx || "")
    .replace(/[()]/g, " ")
    .split(/\s+(?:AND|OR)\s+/)
    .map((t) => t.trim());
  return terms.length > 0 && terms.every((t) => LICENCES.some((re) => re.test(t)));
}

// Names of other DJ apps: the gallery lists original looks only.
const OTHER_APPS = /\b(rekordbox|serato|traktor|virtual ?dj|djay|engine ?dj|mixxx|cross ?dj|denon|pioneer)\b/i;

export function namesAnotherApp(...texts) {
  return texts.some((t) => OTHER_APPS.test(String(t || "")));
}

// --- The checker (crates/skin-wasm) ---

let instance = null;

async function checker(env) {
  if (!instance) {
    const module = env.SKIN_WASM || (await import("./_wasm.js")).default;
    // The module carries imports from a dependency's web build that checking
    // never calls; each one throws if it ever is.
    const imports = {};
    for (const i of WebAssembly.Module.imports(module)) {
      (imports[i.module] ||= {})[i.name] = () => {
        throw new Error(`the skin checker called ${i.name}`);
      };
    }
    instance = await WebAssembly.instantiate(module, imports);
    if (instance.instance) instance = instance.instance;
  }
  return instance.exports;
}

// The checker's report on a .opendjskin (see crates/skin-wasm): ok, errors,
// warnings, the manifest and each scheme's colours.
export async function check(env, bytes) {
  const w = await checker(env);
  const ptr = w.alloc(bytes.length);
  new Uint8Array(w.memory.buffer, ptr, bytes.length).set(bytes);
  const len = w.check(ptr, bytes.length);
  w.dealloc(ptr, bytes.length);
  const out = new Uint8Array(w.memory.buffer, w.report_ptr(), len);
  return JSON.parse(new TextDecoder().decode(out));
}

// The schemes as the previews draw them.
// What a skin brings ("Full skin", "Dark + Light", "Icons" …), from the
// latest version's report; reports from before chips get the sides only.
export function chips(s) {
  try {
    const c = s.chips_json ? JSON.parse(s.chips_json) : null;
    if (Array.isArray(c)) return c.filter((x) => typeof x === "string").slice(0, 12);
  } catch {}
  const bases = new Set((JSON.parse(s.look || "[]") || []).map((l) => l.base));
  const sides = bases.has("dark") && bases.has("light") ? "Dark + Light" : bases.has("light") ? "Light only" : "Dark only";
  return ["Colors", sides];
}

export function look(report) {
  return report.schemes.map((s) => ({
    name: s.name,
    base: s.base,
    bases: s.bases,
    preview: s.preview,
    style: { roundness: s.style.roundness, radius: s.style.radius },
    ...(s.picture && { picture: s.picture }),
  }));
}

// Tags from the schemes, plus the author's own picks.
export function tagsFor(report, picked) {
  const tags = new Set();
  // openDJ Studio's skins (add-studio-skins); openDJ's Get skins leaves them out.
  if (report.app === "studio") tags.add("studio");
  for (const s of report.schemes) {
    tags.add(s.base);
    if (/contrast/i.test(s.name)) tags.add("high-contrast");
  }
  for (const t of picked) if (AUTHOR_TAGS.includes(t)) tags.add(t);
  return SKIN_TAGS.filter((t) => tags.has(t));
}

// "1.2.0" -> [1, 2, 0]; compares versions part by part.
export function newer(a, b) {
  const p = (v) => String(v || "0").split(/[.+-]/).map((x) => Number(x) || 0);
  const [x, y] = [p(a), p(b)];
  for (let i = 0; i < Math.max(x.length, y.length); i++) {
    if ((x[i] || 0) !== (y[i] || 0)) return (x[i] || 0) > (y[i] || 0);
  }
  return false;
}

// --- Reading skins back ---

export const SKIN_COLUMNS = `s.*, u.login AS author_login, u.avatar AS author_avatar,
  (SELECT AVG(stars) FROM skin_ratings r WHERE r.skin = s.id) AS rating_avg,
  (SELECT COUNT(*) FROM skin_ratings r WHERE r.skin = s.id) AS rating_count,
  (SELECT json_extract(v.report, '$.chips') FROM skin_versions v
     WHERE v.skin = s.id AND v.number = s.latest) AS chips_json`;

export const SKIN_FROM = "FROM skins s LEFT JOIN users u ON u.id = s.author AND u.deleted = 0";

export function shape(s) {
  return {
    id: s.id,
    slug: s.slug,
    skin_id: s.skin_id,
    name: s.name,
    description: s.description,
    author: s.author_login ? { login: s.author_login, avatar: s.author_avatar } : { login: null },
    license: s.license,
    tags: JSON.parse(s.tags),
    look: JSON.parse(s.look),
    chips: chips(s),
    status: s.status,
    version: s.version,
    number: s.latest,
    rating: s.rating_count ? { average: Math.round(s.rating_avg * 10) / 10, count: s.rating_count } : null,
    downloads: s.downloads,
    created: s.created,
    updated: s.updated,
  };
}

export async function findSkin(env, slug) {
  if (typeof slug !== "string" || !/^[a-z0-9]+(-[a-z0-9]+)*$/.test(slug)) throw new HttpError(404, "No such skin.");
  const s = await db(env).prepare(`SELECT ${SKIN_COLUMNS} ${SKIN_FROM} WHERE s.slug = ?`).bind(slug).first();
  if (!s) throw new HttpError(404, "No such skin.");
  return s;
}

export function canSee(s, user) {
  return s.status === "published" || (user && (user.role === "maintainer" || user.id === s.author));
}
