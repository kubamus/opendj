// GET /api/me: the signed-in user (or {user: null}), their mappings,
// including drafts, and the mappings they follow.
// DELETE /api/me: deletes the account: login and avatar are cleared,
//   ratings, reports, follows and comments removed; mappings stay under
//   "former user" (ask the maintainers to remove them).

import { SESSION_COOKIE, cookie, currentUser, db, handle, json, requireUser } from "./mappings/_lib.js";

export const onRequestGet = handle(async ({ request, env }) => {
  const user = await currentUser(request, env);
  const turnstile = env.TURNSTILE_SITE_KEY || null;
  if (!user) return json({ user: null, turnstile });
  const d = db(env);
  const [mine, follows] = await Promise.all([
    d
      .prepare("SELECT id, name, controller, status, latest, updated FROM mappings WHERE author = ? ORDER BY updated DESC")
      .bind(user.id)
      .all(),
    d
      .prepare(
        `SELECT m.id, m.name, m.controller, m.latest, m.updated FROM follows f JOIN mappings m ON m.id = f.mapping
         WHERE f.user = ? AND m.status = 'published' ORDER BY m.updated DESC`,
      )
      .bind(user.id)
      .all(),
  ]);
  return json({ user, mappings: mine.results, follows: follows.results, turnstile });
});

export const onRequestDelete = handle(async ({ request, env }) => {
  const user = await requireUser(request, env);
  const d = db(env);
  await d.batch([
    d.prepare("DELETE FROM ratings WHERE user = ?").bind(user.id),
    d.prepare("DELETE FROM works WHERE user = ?").bind(user.id),
    d.prepare("DELETE FROM follows WHERE user = ?").bind(user.id),
    d.prepare("UPDATE comments SET body = '', hidden = 1, user = NULL WHERE user = ?").bind(user.id),
    d.prepare("DELETE FROM flags WHERE user = ?").bind(user.id),
    d.prepare("UPDATE users SET login = '', avatar = '', deleted = 1 WHERE id = ?").bind(user.id),
  ]);
  return json({ deleted: true }, 200, { "set-cookie": cookie(SESSION_COOKIE, "", 0) });
});
