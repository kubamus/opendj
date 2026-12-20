// GET /api/mappings/:id/download[?version=N][&file=<script>.js]: the
// mapping file (or one of its scripts). No sign-in needed.

import { HttpError, canSee, currentUser, day, db, findMapping, handle } from "../_lib.js";

export const onRequestGet = handle(async ({ request, env, params }) => {
  const url = new URL(request.url);
  const m = await findMapping(env, params.id);
  const user = m.status === "published" ? null : await currentUser(request, env);
  if (!canSee(m, user)) throw new HttpError(404, "No such mapping.");
  const number = Number(url.searchParams.get("version")) || m.latest;
  const d = db(env);
  const v = await d
    .prepare("SELECT file_key, scripts, status FROM versions WHERE mapping = ? AND number = ?")
    .bind(m.id, number)
    .first();
  const mine = user && (user.id === m.author || user.role === "maintainer");
  if (!v || (v.status !== "published" && !mine)) throw new HttpError(404, "No such version.");
  const script = url.searchParams.get("file");
  let key = v.file_key;
  let name = key.split("/").pop();
  if (script) {
    if (!JSON.parse(v.scripts).includes(script)) throw new HttpError(404, "No such script.");
    key = `${key.slice(0, key.lastIndexOf("/"))}/${script}`;
    name = script;
  }
  const obj = await env.MAPPING_FILES?.get(key);
  if (!obj) throw new HttpError(404, "The file is missing.");
  if (!script && m.status === "published") {
    await d.batch([
      d.prepare("UPDATE mappings SET downloads = downloads + 1 WHERE id = ?").bind(m.id),
      d
        .prepare(
          `INSERT INTO downloads (mapping, day, count) VALUES (?, ?, 1)
           ON CONFLICT (mapping, day) DO UPDATE SET count = count + 1`,
        )
        .bind(m.id, day()),
    ]);
  }
  return new Response(obj.body, {
    headers: {
      "content-type": script ? "text/javascript; charset=utf-8" : "application/json; charset=utf-8",
      "content-disposition": `attachment; filename="${name.replace(/"/g, "")}"`,
      "cache-control": "no-store",
      "x-content-type-options": "nosniff",
    },
  });
});
