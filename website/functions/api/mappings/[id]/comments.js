// POST /api/mappings/:id/comments {body, parent?, version?,
// "cf-turnstile-response"}: a plain-text comment or reply.

import {
  HttpError,
  MAX_COMMENT,
  body,
  db,
  findMapping,
  handle,
  json,
  now,
  requireUser,
  spend,
  text,
  turnstile,
} from "../_lib.js";

export const onRequestPost = handle(async ({ request, env, params }) => {
  const user = await requireUser(request, env);
  const m = await findMapping(env, params.id);
  if (m.status !== "published") throw new HttpError(404, "No such mapping.");
  const b = await body(request);
  const said = text(b.body, MAX_COMMENT);
  if (!said) throw new HttpError(400, "Write something first.");
  const d = db(env);
  let parent = null;
  if (b.parent) {
    const p = await d
      .prepare("SELECT id FROM comments WHERE id = ? AND mapping = ? AND hidden = 0")
      .bind(Number(b.parent), m.id)
      .first();
    if (!p) throw new HttpError(404, "The comment you're replying to is gone.");
    parent = p.id;
  }
  await turnstile(env, b["cf-turnstile-response"], request);
  await spend(env, user, "comment");
  const c = await d
    .prepare(
      `INSERT INTO comments (mapping, version, parent, user, body, created)
       VALUES (?, ?, ?, ?, ?, ?) RETURNING id`,
    )
    .bind(m.id, Number(b.version) || m.latest || null, parent, user.id, said, now())
    .first();
  return json({ id: c.id }, 201);
});
