// GET /api/skins/:slug: one skin with its versions (and each one's checks),
//   comments and the signed-in user's own rating.
// PATCH /api/skins/:slug (author): {description?, tags?}.
// DELETE /api/skins/:slug (author or maintainer): takes it down.

import { HttpError, body, currentUser, db, handle, json, now, requireUser, text } from "../../mappings/_lib.js";
import { AUTHOR_TAGS, MAX_DESCRIPTION, canSee, findSkin, shape } from "../_lib.js";

export const onRequestGet = handle(async ({ request, env, params }) => {
  const user = await currentUser(request, env);
  const s = await findSkin(env, params.slug);
  if (!canSee(s, user)) throw new HttpError(404, "No such skin.");
  const d = db(env);
  const [versions, comments] = await Promise.all([
    d
      .prepare("SELECT number, version, notes, size, report, created FROM skin_versions WHERE skin = ? ORDER BY number DESC")
      .bind(s.id)
      .all(),
    d
      .prepare(
        `SELECT c.id, c.version, c.parent, c.body, c.created, c.hidden, u.login, u.avatar
         FROM skin_comments c LEFT JOIN users u ON u.id = c.user AND u.deleted = 0
         WHERE c.skin = ? ${user?.role === "maintainer" ? "" : "AND c.hidden = 0"} ORDER BY c.id`,
      )
      .bind(s.id)
      .all(),
  ]);
  let own = null;
  if (user) {
    const r = await d.prepare("SELECT stars FROM skin_ratings WHERE skin = ? AND user = ?").bind(s.id, user.id).first();
    own = { stars: r?.stars || null, author: user.id === s.author };
  }
  return json({
    skin: shape(s),
    versions: versions.results.map((v) => {
      const r = JSON.parse(v.report);
      return {
        number: v.number,
        version: v.version,
        notes: v.notes,
        size: v.size,
        skin_api: r.skin_api,
        warnings: r.warnings,
        schemes: r.schemes.map((sc) => ({ name: sc.name, base: sc.base, sets: sc.sets, low_contrast: sc.low_contrast, ...(sc.shape_colors && { shape_colors: sc.shape_colors }) })),
        assets: r.assets || null,
        created: v.created,
      };
    }),
    comments: comments.results.map((c) => ({
      id: c.id,
      version: c.version,
      parent: c.parent,
      body: c.body,
      author: c.login ? { login: c.login, avatar: c.avatar } : { login: null },
      hidden: !!c.hidden,
      created: c.created,
    })),
    own,
  });
});

export const onRequestPatch = handle(async ({ request, env, params }) => {
  const user = await requireUser(request, env);
  const s = await findSkin(env, params.slug);
  if (s.author !== user.id || s.status === "hidden") throw new HttpError(403, "Only its author can change it.");
  const b = await body(request);
  const description = b.description === undefined ? s.description : text(b.description, MAX_DESCRIPTION);
  let tags = JSON.parse(s.tags);
  if (Array.isArray(b.tags)) {
    tags = [...tags.filter((t) => !AUTHOR_TAGS.includes(t)), ...b.tags.filter((t) => AUTHOR_TAGS.includes(t))];
  }
  await db(env)
    .prepare("UPDATE skins SET description = ?, tags = ?, updated = ? WHERE id = ?")
    .bind(description, JSON.stringify([...new Set(tags)]), now(), s.id)
    .run();
  return json({ slug: s.slug });
});

export const onRequestDelete = handle(async ({ request, env, params }) => {
  const user = await requireUser(request, env);
  const s = await findSkin(env, params.slug);
  if (s.author !== user.id && user.role !== "maintainer") throw new HttpError(403, "Only its author can remove it.");
  await db(env).prepare("UPDATE skins SET status = 'hidden', updated = ? WHERE id = ?").bind(now(), s.id).run();
  return json({ slug: s.slug, status: "hidden" });
});
