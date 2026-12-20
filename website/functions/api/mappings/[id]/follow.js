// POST /api/mappings/:id/follow: follow a mapping's new versions (shown on
// the user's page; no email is kept). DELETE unfollows.

import { HttpError, db, findMapping, handle, json, requireUser } from "../_lib.js";

export const onRequestPost = handle(async ({ request, env, params }) => {
  const user = await requireUser(request, env);
  const m = await findMapping(env, params.id);
  if (m.status !== "published") throw new HttpError(404, "No such mapping.");
  await db(env)
    .prepare("INSERT OR IGNORE INTO follows (mapping, user) VALUES (?, ?)")
    .bind(m.id, user.id)
    .run();
  return json({ following: true });
});

export const onRequestDelete = handle(async ({ request, env, params }) => {
  const user = await requireUser(request, env);
  await db(env)
    .prepare("DELETE FROM follows WHERE mapping = ? AND user = ?")
    .bind(Number(params.id) || 0, user.id)
    .run();
  return json({ following: false });
});
