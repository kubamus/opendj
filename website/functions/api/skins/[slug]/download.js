// GET /api/skins/:slug/download[?number=N][&preview=1]: the .opendjskin.
// No sign-in needed; openDJ's Get skins and opendj://skin links fetch it
// here. A preview (openDJ showing it for now) isn't counted as a download.

import { HttpError, currentUser, day, db, handle } from "../../mappings/_lib.js";
import { canSee, findSkin } from "../_lib.js";

export const onRequestGet = handle(async ({ request, env, params }) => {
  const url = new URL(request.url);
  const s = await findSkin(env, params.slug);
  const user = s.status === "published" ? null : await currentUser(request, env);
  if (!canSee(s, user)) throw new HttpError(404, "No such skin.");
  const number = Number(url.searchParams.get("number")) || s.latest;
  const d = db(env);
  const v = await d.prepare("SELECT file_key FROM skin_versions WHERE skin = ? AND number = ?").bind(s.id, number).first();
  if (!v) throw new HttpError(404, "No such version.");
  const obj = await env.MAPPING_FILES?.get(v.file_key);
  if (!obj) throw new HttpError(404, "The file is missing.");
  if (s.status === "published" && url.searchParams.get("preview") !== "1") {
    await d.batch([
      d.prepare("UPDATE skins SET downloads = downloads + 1 WHERE id = ?").bind(s.id),
      d
        .prepare(
          `INSERT INTO skin_downloads (skin, day, count) VALUES (?, ?, 1)
           ON CONFLICT (skin, day) DO UPDATE SET count = count + 1`,
        )
        .bind(s.id, day()),
    ]);
  }
  return new Response(obj.body, {
    headers: {
      "content-type": "application/zip",
      "content-disposition": `attachment; filename="${s.slug}.opendjskin"`,
      "cache-control": "no-store",
      "x-content-type-options": "nosniff",
    },
  });
});
