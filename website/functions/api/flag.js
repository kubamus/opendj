// POST /api/flag {kind: "mapping"|"comment"|"skin"|"skin_comment", id, reason}: report something
// to the maintainers. One report per user and item.

import { HttpError, body, db, handle, json, now, requireUser, spend, text } from "./mappings/_lib.js";

export const onRequestPost = handle(async ({ request, env }) => {
  const user = await requireUser(request, env);
  const b = await body(request);
  const table = { mapping: "mappings", comment: "comments", skin: "skins", skin_comment: "skin_comments" }[b.kind];
  if (!table) throw new HttpError(400, "Report a mapping, a skin or a comment.");
  const reason = text(b.reason, 500);
  if (!reason) throw new HttpError(400, "Say what's wrong.");
  const d = db(env);
  const found = await d.prepare(`SELECT id FROM ${table} WHERE id = ?`).bind(Number(b.id) || 0).first();
  if (!found) throw new HttpError(404, "Nothing to report there.");
  await spend(env, user, "flag");
  await d
    .prepare(
      `INSERT INTO flags (kind, target, user, reason, created) VALUES (?, ?, ?, ?, ?)
       ON CONFLICT (kind, target, user) DO UPDATE SET reason = excluded.reason, resolved = 0`,
    )
    .bind(b.kind, found.id, user.id, reason, now())
    .run();
  return json({ reported: true }, 201);
});
