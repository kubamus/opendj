// POST /api/mappings/:id/rate {stars: 1-5}: one rating per user, changeable.
// DELETE takes it back.

import { HttpError, body, db, findMapping, handle, json, now, requireUser, spend } from "../_lib.js";

async function target(request, env, params) {
  const user = await requireUser(request, env);
  const m = await findMapping(env, params.id);
  if (m.status !== "published") throw new HttpError(404, "No such mapping.");
  if (m.author === user.id) throw new HttpError(403, "You can't rate your own mapping.");
  return { user, m };
}

export const onRequestPost = handle(async ({ request, env, params }) => {
  const { user, m } = await target(request, env, params);
  const { stars } = await body(request);
  if (![1, 2, 3, 4, 5].includes(stars)) throw new HttpError(400, "Give 1 to 5 stars.");
  await spend(env, user, "rate");
  await db(env)
    .prepare(
      `INSERT INTO ratings (mapping, user, stars, updated) VALUES (?, ?, ?, ?)
       ON CONFLICT (mapping, user) DO UPDATE SET stars = excluded.stars, updated = excluded.updated`,
    )
    .bind(m.id, user.id, stars, now())
    .run();
  return json({ stars });
});

export const onRequestDelete = handle(async ({ request, env, params }) => {
  const { user, m } = await target(request, env, params);
  await db(env).prepare("DELETE FROM ratings WHERE mapping = ? AND user = ?").bind(m.id, user.id).run();
  return json({ stars: null });
});
