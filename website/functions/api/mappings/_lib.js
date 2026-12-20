// Shared pieces of the community mapping directory (openspec change
// add-mapping-directory): sign-in sessions, JSON answers, limits, the bot
// check and the validator. The database is bound as MAPPINGS_DB
// (mappings-schema.sql) and the files bucket as MAPPING_FILES; the rest is
// set in the Pages project's environment variables:
//
//   GITHUB_CLIENT_ID      the GitHub OAuth app's client id
//   GITHUB_CLIENT_SECRET  its secret (encrypted)
//   SESSION_SECRET        signs the sign-in cookie (encrypted, 32+ characters)
//   TURNSTILE_SECRET      Cloudflare Turnstile secret for submit and comment
//   MAPPING_MAINTAINERS   GitHub logins, comma-separated, who moderate
//
// Only the GitHub id, login and avatar are kept (see /privacy/).

export const SESSION_COOKIE = "opendj_session";
const SESSION_DAYS = 30;

// Per user and day.
export const LIMITS = { submit: 5, comment: 30, rate: 200, report: 50, flag: 20 };
export const MAX_FILE = 512 * 1024;
export const MAX_SCRIPTS = 8;
export const MAX_DESCRIPTION = 500;
export const MAX_NOTES = 2000;
export const MAX_COMMENT = 2000;
export const LICENCE = "GPL-2.0-or-later";

export function json(body, status = 200, headers = {}) {
  return new Response(JSON.stringify(body), {
    status,
    headers: { "content-type": "application/json", "cache-control": "no-store", ...headers },
  });
}

export const fail = (status, error) => json({ error }, status);

export function now() {
  return new Date().toISOString();
}

export function day(d = new Date()) {
  return d.toISOString().slice(0, 10);
}

// "Pioneer DDJ-FLX4" -> "pioneer-ddj-flx4", like website/tools/controllers.py.
export function slug(text) {
  return String(text || "")
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "")
    .slice(0, 80);
}

export const isSlug = (s) => typeof s === "string" && /^[a-z0-9]+(-[a-z0-9]+)*$/.test(s) && s.length <= 80;

// A plain-text field: trimmed, control characters out, at most `max` long.
export function text(value, max) {
  if (typeof value !== "string") return "";
  return value
    .replace(/[\u0000-\u0008\u000b\u000c\u000e-\u001f\u007f]/g, "")
    .trim()
    .slice(0, max);
}

export function db(env) {
  const d = env.MAPPINGS_DB;
  if (!d) throw new HttpError(503, "The mapping directory isn't set up yet.");
  return d;
}

export class HttpError extends Error {
  constructor(status, message) {
    super(message);
    this.status = status;
  }
}

// Runs a handler, turning HttpErrors into JSON answers.
export function handle(fn) {
  return async (ctx) => {
    try {
      if (!["GET", "HEAD"].includes(ctx.request.method)) sameOrigin(ctx.request);
      return await fn(ctx);
    } catch (e) {
      if (e instanceof HttpError) {
        return json(e.report ? { error: e.message, report: e.report } : { error: e.message }, e.status);
      }
      throw e;
    }
  };
}

// Changes come only from opendj.app's own pages.
function sameOrigin(request) {
  const origin = request.headers.get("origin");
  if (origin && origin !== new URL(request.url).origin) {
    throw new HttpError(403, "Requests must come from opendj.app.");
  }
}

// --- Sessions: "<user id>.<expires, unix seconds>.<HMAC-SHA256>" ---

const enc = new TextEncoder();

async function key(secret) {
  if (!secret || secret.length < 32) throw new HttpError(503, "Sign-in isn't set up yet.");
  return crypto.subtle.importKey("raw", enc.encode(secret), { name: "HMAC", hash: "SHA-256" }, false, [
    "sign",
    "verify",
  ]);
}

const b64url = (buf) =>
  btoa(String.fromCharCode(...new Uint8Array(buf)))
    .replace(/\+/g, "-")
    .replace(/\//g, "_")
    .replace(/=+$/, "");

export async function sign(secret, value) {
  const k = await key(secret);
  return `${value}.${b64url(await crypto.subtle.sign("HMAC", k, enc.encode(value)))}`;
}

export async function unsign(secret, signed) {
  const at = (signed || "").lastIndexOf(".");
  if (at < 0) return null;
  const value = signed.slice(0, at);
  const expected = await sign(secret, value);
  // Same length, compared in full.
  if (expected.length !== signed.length) return null;
  let diff = 0;
  for (let i = 0; i < expected.length; i++) diff |= expected.charCodeAt(i) ^ signed.charCodeAt(i);
  return diff === 0 ? value : null;
}

export function readCookie(request, name) {
  const found = (request.headers.get("cookie") || "")
    .split(";")
    .map((c) => c.trim())
    .find((c) => c.startsWith(`${name}=`));
  return found ? decodeURIComponent(found.slice(name.length + 1)) : null;
}

export function cookie(name, value, maxAge, path = "/") {
  return `${name}=${encodeURIComponent(value)}; Path=${path}; Max-Age=${maxAge}; Secure; HttpOnly; SameSite=Lax`;
}

export async function sessionCookie(env, userId) {
  const expires = Math.floor(Date.now() / 1000) + SESSION_DAYS * 86400;
  return cookie(SESSION_COOKIE, await sign(env.SESSION_SECRET, `${userId}.${expires}`), SESSION_DAYS * 86400);
}

// The signed-in user, or null.
export async function currentUser(request, env) {
  const raw = readCookie(request, SESSION_COOKIE);
  if (!raw || !env.SESSION_SECRET) return null;
  const value = await unsign(env.SESSION_SECRET, raw);
  if (!value) return null;
  const [id, expires] = value.split(".").map(Number);
  if (!id || !(expires > Date.now() / 1000)) return null;
  const user = await db(env)
    .prepare("SELECT id, login, avatar, role FROM users WHERE id = ? AND deleted = 0")
    .bind(id)
    .first();
  return user || null;
}

export async function requireUser(request, env) {
  const user = await currentUser(request, env);
  if (!user) throw new HttpError(401, "Sign in with GitHub first.");
  return user;
}

export async function requireMaintainer(request, env) {
  const user = await requireUser(request, env);
  if (user.role !== "maintainer") throw new HttpError(403, "Only maintainers can do this.");
  return user;
}

export function isMaintainerLogin(env, login) {
  return (env.MAPPING_MAINTAINERS || "")
    .split(",")
    .map((l) => l.trim().toLowerCase())
    .filter(Boolean)
    .includes(String(login).toLowerCase());
}

// --- Limits and the bot check ---

// Counts one `kind` action for the user today; refuses past the limit.
export async function spend(env, user, kind) {
  const d = db(env);
  const today = day();
  const row = await d
    .prepare(
      `INSERT INTO limits (user, day, kind, count) VALUES (?, ?, ?, 1)
       ON CONFLICT (user, day, kind) DO UPDATE SET count = count + 1
       RETURNING count`,
    )
    .bind(user.id, today, kind)
    .first();
  if (row.count > LIMITS[kind]) {
    throw new HttpError(429, `That's the limit for today (${LIMITS[kind]}). Try again tomorrow.`);
  }
}

export async function turnstile(env, token, request) {
  if (!env.TURNSTILE_SECRET) throw new HttpError(503, "The bot check isn't set up yet.");
  if (!token) throw new HttpError(400, "Complete the bot check first.");
  const form = new FormData();
  form.set("secret", String(env.TURNSTILE_SECRET).trim());
  form.set("response", token);
  const ip = request.headers.get("cf-connecting-ip");
  if (ip) form.set("remoteip", ip);
  const res = await fetch("https://challenges.cloudflare.com/turnstile/v0/siteverify", {
    method: "POST",
    body: form,
  });
  const out = await res.json().catch(() => ({}));
  if (!out.success) {
    const codes = (out["error-codes"] || []).join(", ");
    // invalid-input-secret / missing-input-secret mean the server's key is wrong, not the visitor.
    if (/secret/.test(codes)) throw new HttpError(503, `The bot check is set up wrong on the server (${codes}).`);
    throw new HttpError(400, `The bot check didn't pass${codes ? ` (${codes})` : ""}. Try again.`);
  }
}

// --- Validation (crates/mapping-wasm) ---

let instance = null;

async function validator(env) {
  if (!instance) {
    const module = env.MAPPING_WASM || (await import("./_wasm.js")).default;
    instance = await WebAssembly.instantiate(module, {});
    if (instance.instance) instance = instance.instance;
  }
  return instance.exports;
}

function put(w, bytes) {
  const ptr = w.alloc(bytes.length);
  new Uint8Array(w.memory.buffer, ptr, bytes.length).set(bytes);
  return ptr;
}

// The validator's report on a mapping (see crates/mapping-wasm). The device
// file it names comes from the site's own copy of res/controllers/devices.
export async function validate(env, request, mappingText) {
  const w = await validator(env);
  let report = await run(w, mappingText, "");
  const device = report.device;
  if (device && !report.ok && report.issues.some((i) => i.message.includes("isn't in openDJ yet"))) {
    const deviceText = await deviceFile(env, request, device);
    if (deviceText) {
      report = await run(w, mappingText, deviceText);
      // Kept for storing: the download carries its device file.
      Object.defineProperty(report, "deviceText", { value: deviceText, enumerable: false });
    }
  }
  return report;
}

async function run(w, mappingText, deviceText) {
  const m = enc.encode(mappingText);
  const d = enc.encode(deviceText);
  const mp = put(w, m);
  const dp = d.length ? put(w, d) : 0;
  const len = w.check(mp, m.length, dp, d.length);
  w.dealloc(mp, m.length);
  if (d.length) w.dealloc(dp, d.length);
  const out = new Uint8Array(w.memory.buffer, w.report_ptr(), len);
  return JSON.parse(new TextDecoder().decode(out));
}

// The rows `text` changes compared with the official mapping `base`.
export async function changes(env, request, base, mappingText, deviceName) {
  const w = await validator(env);
  const device = deviceName ? (await deviceFile(env, request, deviceName)) || "" : "";
  const bufs = [base, mappingText, device].map((t) => enc.encode(t));
  const ptrs = bufs.map((b) => (b.length ? put(w, b) : 0));
  const len = w.diff(ptrs[0], bufs[0].length, ptrs[1], bufs[1].length, ptrs[2], bufs[2].length);
  bufs.forEach((b, i) => b.length && w.dealloc(ptrs[i], b.length));
  const out = new Uint8Array(w.memory.buffer, w.report_ptr(), len);
  return JSON.parse(new TextDecoder().decode(out));
}

// A file the site serves itself (dist/), or null.
export async function siteFile(env, request, path) {
  if (!env.ASSETS) return null;
  const res = await env.ASSETS.fetch(new URL(path, request.url));
  return res.ok ? res.text() : null;
}

async function deviceFile(env, request, name) {
  if (!env.ASSETS || /[\/\\]|\.\./.test(name)) return null;
  const url = new URL(`/gear/devices/${encodeURIComponent(name)}.opendj-device`, request.url);
  const res = await env.ASSETS.fetch(url);
  return res.ok ? res.text() : null;
}

// --- Reading mappings back ---

// A mapping row as the API shows it.
export function shape(m) {
  return {
    id: m.id,
    slug: m.slug,
    name: m.name,
    controller: m.controller,
    controller_name: m.controller_name,
    description: m.description,
    author: m.author_login ? { login: m.author_login, avatar: m.author_avatar } : { login: null },
    based_on: m.based_on,
    status: m.status,
    has_script: !!m.has_script,
    version: m.latest,
    rating: m.rating_count ? { average: Math.round(m.rating_avg * 10) / 10, count: m.rating_count } : null,
    works: m.works_yes || m.works_no ? { yes: m.works_yes || 0, no: m.works_no || 0 } : null,
    downloads: m.downloads,
    checked_with: m.checked_with,
    created: m.created,
    updated: m.updated,
  };
}

// Columns for `shape`, joined from users, ratings and the latest version's reports.
export const MAPPING_COLUMNS = `m.*, u.login AS author_login, u.avatar AS author_avatar,
  (SELECT AVG(stars) FROM ratings r WHERE r.mapping = m.id) AS rating_avg,
  (SELECT COUNT(*) FROM ratings r WHERE r.mapping = m.id) AS rating_count,
  (SELECT SUM(w.works) FROM works w JOIN versions v ON v.id = w.version
     WHERE v.mapping = m.id AND v.number = m.latest) AS works_yes,
  (SELECT SUM(1 - w.works) FROM works w JOIN versions v ON v.id = w.version
     WHERE v.mapping = m.id AND v.number = m.latest) AS works_no,
  (SELECT opendj_version FROM versions v WHERE v.mapping = m.id AND v.number = m.latest) AS checked_with`;

export const MAPPING_FROM = "FROM mappings m LEFT JOIN users u ON u.id = m.author AND u.deleted = 0";

export async function findMapping(env, id) {
  if (!/^\d+$/.test(String(id))) throw new HttpError(404, "No such mapping.");
  const m = await db(env)
    .prepare(`SELECT ${MAPPING_COLUMNS} ${MAPPING_FROM} WHERE m.id = ?`)
    .bind(Number(id))
    .first();
  if (!m) throw new HttpError(404, "No such mapping.");
  return m;
}

// Drafts and items under review show only to their author and maintainers;
// hidden ones only to maintainers.
export function canSee(m, user) {
  if (m.status === "published") return true;
  if (!user) return false;
  if (user.role === "maintainer") return true;
  return m.status !== "hidden" && m.author === user.id;
}

export async function body(request) {
  const type = request.headers.get("content-type") || "";
  if (!type.includes("application/json")) throw new HttpError(415, "Send JSON.");
  const t = await request.text();
  if (t.length > 16 * 1024) throw new HttpError(413, "Too long.");
  try {
    return JSON.parse(t);
  } catch {
    throw new HttpError(400, "That isn't JSON.");
  }
}
