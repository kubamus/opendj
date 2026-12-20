// GET /api/mappings/:id: one mapping with its versions, comments and the
//   signed-in user's own rating, report and follow.
// PATCH /api/mappings/:id (author): {description?, name?, publish: true}.
// DELETE /api/mappings/:id (author or maintainer): hides it.

import {
  HttpError,
  MAX_DESCRIPTION,
  body,
  canSee,
  currentUser,
  db,
  findMapping,
  handle,
  json,
  now,
  requireUser,
  shape,
  text,
} from "../_lib.js";

export const onRequestGet = handle(async ({ request, env, params }) => {
  const user = await currentUser(request, env);
  const m = await findMapping(env, params.id);
  if (!canSee(m, user)) throw new HttpError(404, "No such mapping.");
  const d = db(env);
  const mine = user && (user.id === m.author || user.role === "maintainer");
  const versions = await d
    .prepare(
      `SELECT v.id, v.number, v.notes, v.scripts, v.opendj_version, v.status, v.report, v.created,
         (SELECT SUM(works) FROM works w WHERE w.version = v.id) AS yes,
         (SELECT SUM(1 - works) FROM works w WHERE w.version = v.id) AS no
       FROM versions v WHERE v.mapping = ? ${mine ? "" : "AND v.status = 'published'"}
       ORDER BY v.number DESC`,
    )
    .bind(m.id)
    .all();
  const comments = await d
    .prepare(
      `SELECT c.id, c.version, c.parent, c.body, c.created, c.hidden, u.login, u.avatar
       FROM comments c LEFT JOIN users u ON u.id = c.user AND u.deleted = 0
       WHERE c.mapping = ? ${user?.role === "maintainer" ? "" : "AND c.hidden = 0"}
       ORDER BY c.id`,
    )
    .bind(m.id)
    .all();
  let own = null;
  if (user) {
    const [rating, follow] = await Promise.all([
      d.prepare("SELECT stars FROM ratings WHERE mapping = ? AND user = ?").bind(m.id, user.id).first(),
      d.prepare("SELECT 1 AS yes FROM follows WHERE mapping = ? AND user = ?").bind(m.id, user.id).first(),
    ]);
    own = { stars: rating?.stars || null, following: !!follow, author: user.id === m.author };
  }
  let basedOn = null;
  if (m.based_on) {
    const b = await d.prepare("SELECT id, name, status FROM mappings WHERE id = ?").bind(m.based_on).first();
    if (b && b.status === "published") basedOn = { id: b.id, name: b.name };
  }
  return json({
    mapping: { ...shape(m), based_on: basedOn },
    versions: versions.results.map((v) => ({
      number: v.number,
      notes: v.notes,
      scripts: JSON.parse(v.scripts),
      opendj_version: v.opendj_version,
      status: v.status,
      issues: JSON.parse(v.report),
      works: { yes: v.yes || 0, no: v.no || 0 },
      created: v.created,
    })),
    comments: comments.results.map((c) => ({
      id: c.id,
      version: c.version,
      parent: c.parent,
      body: c.body,
      author: c.login ? { login: c.login, avatar: c.avatar } : { login: null },
      hidden: !!c.hidden,
      created: c.created,
    })),
    own,
  });
});

export const onRequestPatch = handle(async ({ request, env, params }) => {
  const user = await requireUser(request, env);
  const m = await findMapping(env, params.id);
  if (m.author !== user.id || m.status === "hidden") throw new HttpError(403, "Only its author can change it.");
  const b = await body(request);
  const name = b.name === undefined ? m.name : text(b.name, 80);
  if (!name) throw new HttpError(400, "Give the mapping a name.");
  const description = b.description === undefined ? m.description : text(b.description, MAX_DESCRIPTION);
  let status = m.status;
  if (b.publish === true && status === "draft") status = m.latest > 0 ? "published" : "review";
  await db(env)
    .prepare("UPDATE mappings SET name = ?, description = ?, status = ?, updated = ? WHERE id = ?")
    .bind(name, description, status, now(), m.id)
    .run();
  return json({ id: m.id, status });
});

export const onRequestDelete = handle(async ({ request, env, params }) => {
  const user = await requireUser(request, env);
  const m = await findMapping(env, params.id);
  if (m.author !== user.id && user.role !== "maintainer") throw new HttpError(403, "Only its author can remove it.");
  await db(env).prepare("UPDATE mappings SET status = 'hidden', updated = ? WHERE id = ?").bind(now(), m.id).run();
  return json({ id: m.id, status: "hidden" });
});
