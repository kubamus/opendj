// POST /api/mappings/:id/works {version, works: true|false, opendj_version,
// note}: a "works for me" report on one version, one per user and version.

import { HttpError, body, db, findMapping, handle, json, now, requireUser, spend, text } from "../_lib.js";

export const onRequestPost = handle(async ({ request, env, params }) => {
  const user = await requireUser(request, env);
  const m = await findMapping(env, params.id);
  if (m.status !== "published") throw new HttpError(404, "No such mapping.");
  const b = await body(request);
  if (typeof b.works !== "boolean") throw new HttpError(400, "Say whether it works.");
  const d = db(env);
  const v = await d
    .prepare("SELECT id FROM versions WHERE mapping = ? AND number = ? AND status = 'published'")
    .bind(m.id, Number(b.version) || m.latest)
    .first();
  if (!v) throw new HttpError(404, "No such version.");
  await spend(env, user, "report");
  await d
    .prepare(
      `INSERT INTO works (version, user, works, opendj_version, note, created) VALUES (?, ?, ?, ?, ?, ?)
       ON CONFLICT (version, user) DO UPDATE SET works = excluded.works,
         opendj_version = excluded.opendj_version, note = excluded.note, created = excluded.created`,
    )
    .bind(v.id, user.id, b.works ? 1 : 0, text(b.opendj_version, 20), text(b.note, 200), now())
    .run();
  return json({ works: b.works });
});
