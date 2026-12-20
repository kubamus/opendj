// POST /api/mappings/:id/versions (author): a new version, multipart like
// POST /api/mappings (file, scripts, notes, opendj_version,
// cf-turnstile-response, action=check|publish). Ratings stay with the
// mapping; "works for me" reports start over with each version.

import { HttpError, db, findMapping, handle, json, now, requireUser, text, MAX_NOTES } from "../_lib.js";
import { readUpload, storeFiles, storedMapping } from "../_upload.js";

export const onRequestPost = handle(async ({ request, env, params }) => {
  const user = await requireUser(request, env);
  const m = await findMapping(env, params.id);
  if (m.author !== user.id || m.status === "hidden") throw new HttpError(403, "Only its author can add versions.");
  const up = await readUpload(request, env, user);
  if (up.action === "check") {
    const { mapping: _, ...report } = up.report;
    return json({ report, missing: up.scripts.missing });
  }
  await up.approve();
  const d = db(env);
  const last = await d.prepare("SELECT MAX(number) AS n FROM versions WHERE mapping = ?").bind(m.id).first();
  const number = (last?.n || 0) + 1;
  const hasScript = up.report.scripts.length > 0;
  const status = hasScript ? "review" : "published";
  const key = await storeFiles(env, m.id, number, m.slug, storedMapping(up.report, user), up.scripts);
  const t = now();
  await d.batch([
    d
      .prepare(
        `INSERT INTO versions (mapping, number, notes, file_key, scripts, opendj_version, status, report, created)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)`,
      )
      .bind(
        m.id, number, text(up.form.get("notes"), MAX_NOTES), key, JSON.stringify(up.report.scripts),
        text(up.form.get("opendj_version"), 20), status, JSON.stringify(up.report.issues), t,
      ),
    status === "published"
      ? d
          .prepare("UPDATE mappings SET latest = ?, has_script = 0, updated = ? WHERE id = ?")
          .bind(number, t, m.id)
      : d.prepare("UPDATE mappings SET updated = ? WHERE id = ?").bind(t, m.id),
  ]);
  const { mapping: _, ...report } = up.report;
  return json({ id: m.id, version: number, status, report }, 201);
});
