// GET /api/mappings: published community mappings.
//   ?controller=<gear slug>  one controller's
//   ?author=<GitHub login>   one author's, with `author` (since, downloads)
//   ?sort=top|recent|downloads|trending (default top)
//   ?page=N (50 a page)
// POST /api/mappings: a new mapping (multipart: file, scripts, name,
//   controller, controller_name, description, notes, opendj_version,
//   based_on, action=check|draft|publish, cf-turnstile-response).
//   action=check only answers the validator's report.

import {
  HttpError,
  MAPPING_COLUMNS,
  MAPPING_FROM,
  MAX_DESCRIPTION,
  MAX_NOTES,
  db,
  findMapping,
  canSee,
  handle,
  isSlug,
  json,
  now,
  requireUser,
  shape,
  slug,
  text,
} from "./_lib.js";
import { UploadRefused, readUpload, storeFiles, storedMapping } from "./_upload.js";

const PAGE = 50;

const ORDER = {
  top: "rating_avg IS NULL, rating_avg DESC, rating_count DESC, m.updated DESC",
  recent: "m.updated DESC",
  downloads: "m.downloads DESC, m.updated DESC",
  trending: `(SELECT COALESCE(SUM(count), 0) FROM downloads d
     WHERE d.mapping = m.id AND d.day >= date('now', '-7 days')) DESC, m.updated DESC`,
};

export const onRequestGet = handle(async ({ request, env }) => {
  const url = new URL(request.url);
  const where = ["m.status = 'published'"];
  const binds = [];
  const controller = url.searchParams.get("controller");
  if (controller) {
    if (!isSlug(controller)) throw new HttpError(400, "That isn't a controller.");
    where.push("m.controller = ?");
    binds.push(controller);
  }
  const author = url.searchParams.get("author");
  if (author) {
    where.push("u.login = ? COLLATE NOCASE");
    binds.push(text(author, 40));
  }
  const order = ORDER[url.searchParams.get("sort") || "top"];
  if (!order) throw new HttpError(400, "Sort by top, recent, downloads or trending.");
  const page = Math.max(0, Number(url.searchParams.get("page")) || 0);
  const rows = await db(env)
    .prepare(
      `SELECT ${MAPPING_COLUMNS} ${MAPPING_FROM} WHERE ${where.join(" AND ")}
       ORDER BY ${order} LIMIT ${PAGE + 1} OFFSET ${page * PAGE}`,
    )
    .bind(...binds)
    .all();
  const list = rows.results.slice(0, PAGE).map(shape);
  const out = { mappings: list, more: rows.results.length > PAGE };
  if (author) {
    // For the author's page: member since and downloads of all their mappings.
    out.author = await db(env)
      .prepare(
        `SELECT u.login, u.avatar, u.created AS since,
           (SELECT COALESCE(SUM(downloads), 0) FROM mappings m
             WHERE m.author = u.id AND m.status = 'published') AS downloads
         FROM users u WHERE u.login = ? COLLATE NOCASE AND u.deleted = 0`,
      )
      .bind(text(author, 40))
      .first();
  }
  return json(out);
});

export const onRequestPost = handle(async ({ request, env }) => {
  const user = await requireUser(request, env);
  const up = await readUpload(request, env, user);
  if (up.action === "check") return json({ report: withoutMapping(up.report), missing: up.scripts.missing });
  if (!["draft", "publish"].includes(up.action)) throw new HttpError(400, "Use check, draft or publish.");
  if (!up.report.ok) throw new UploadRefused(up.report);
  const f = up.form;
  const name = text(f.get("name"), 80) || text(up.report.name, 80);
  if (!name) throw new HttpError(400, "Give the mapping a name.");
  const controllerName = text(f.get("controller_name"), 80) || up.report.controller || up.report.device || "";
  const controller = text(f.get("controller"), 80) || slug(controllerName);
  if (!isSlug(controller) || !controllerName) throw new HttpError(400, "Pick the controller.");
  let basedOn = null;
  if (f.get("based_on")) {
    const base = await findMapping(env, f.get("based_on"));
    if (!canSee(base, user)) throw new HttpError(404, "No such mapping to base this on.");
    basedOn = base.id;
  }
  await up.approve();
  const hasScript = up.report.scripts.length > 0;
  const status = up.action === "draft" ? "draft" : hasScript ? "review" : "published";
  const t = now();
  const d = db(env);
  const m = await d
    .prepare(
      `INSERT INTO mappings (slug, name, controller, controller_name, description, author, based_on,
         status, has_script, latest, created, updated)
       VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?) RETURNING id`,
    )
    .bind(
      slug(name) || "mapping", name, controller, controllerName,
      text(f.get("description"), MAX_DESCRIPTION), user.id, basedOn, status, hasScript ? 1 : 0,
      hasScript ? 0 : 1, t, t,
    )
    .first();
  const key = await storeFiles(env, m.id, 1, slug(name) || "mapping", storedMapping(up.report, user), up.scripts);
  await d
    .prepare(
      `INSERT INTO versions (mapping, number, notes, file_key, scripts, opendj_version, status, report, created)
       VALUES (?, 1, ?, ?, ?, ?, ?, ?, ?)`,
    )
    .bind(
      m.id, text(f.get("notes"), MAX_NOTES), key, JSON.stringify(up.report.scripts),
      text(f.get("opendj_version"), 20), hasScript ? "review" : "published",
      JSON.stringify(up.report.issues), t,
    )
    .run();
  return json({ id: m.id, controller, status, report: withoutMapping(up.report) }, 201);
});

function withoutMapping(report) {
  const { mapping: _, ...rest } = report;
  return rest;
}
