// POST /api/skins/:slug/rate {stars: 1-5}: one rating per user, changeable.
// DELETE takes it back.

import { HttpError, body, db, handle, json, now, requireUser, spend } from "../../mappings/_lib.js";
import { findSkin } from "../_lib.js";

async function target(request, env, params) {
  const user = await requireUser(request, env);
  const s = await findSkin(env, params.slug);
  if (s.status !== "published") throw new HttpError(404, "No such skin.");
  if (s.author === user.id) throw new HttpError(403, "You can't rate your own skin.");
  return { user, s };
}

export const onRequestPost = handle(async ({ request, env, params }) => {
  const { user, s } = await target(request, env, params);
  const { stars } = await body(request);
  if (![1, 2, 3, 4, 5].includes(stars)) throw new HttpError(400, "Give 1 to 5 stars.");
  await spend(env, user, "rate");
  await db(env)
    .prepare(
      `INSERT INTO skin_ratings (skin, user, stars, updated) VALUES (?, ?, ?, ?)
       ON CONFLICT (skin, user) DO UPDATE SET stars = excluded.stars, updated = excluded.updated`,
    )
    .bind(s.id, user.id, stars, now())
    .run();
  return json({ stars });
});

export const onRequestDelete = handle(async ({ request, env, params }) => {
  const { user, s } = await target(request, env, params);
  await db(env).prepare("DELETE FROM skin_ratings WHERE skin = ? AND user = ?").bind(s.id, user.id).run();
  return json({ stars: null });
});
