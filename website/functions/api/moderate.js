// The maintainers' queue for the mapping directory and the skin gallery.
// GET /api/moderate: versions with scripts waiting for review, and open
//   reports.
// POST /api/moderate {action, kind, id[, version]}:
//   approve (mapping + version): publishes a reviewed version;
//   hide / restore (mapping, comment, skin or skin_comment);
//   resolve (flag): closes a report;
//   promote (mapping + version): opens a pull request adding the mapping to
//     res/controllers, crediting its author (needs GITHUB_PROMOTE_TOKEN, a
//     token that can push branches and open pull requests on
//     GITHUB_PROMOTE_REPO, default openwave-studio/opendj).

import { HttpError, body, db, handle, json, now, requireMaintainer } from "./mappings/_lib.js";

export const onRequestGet = handle(async ({ request, env }) => {
  await requireMaintainer(request, env);
  const d = db(env);
  const [review, flags] = await Promise.all([
    d
      .prepare(
        `SELECT m.id, m.name, m.controller_name, v.number, v.scripts, v.created, u.login
         FROM versions v JOIN mappings m ON m.id = v.mapping LEFT JOIN users u ON u.id = m.author
         WHERE v.status = 'review' AND m.status IN ('review', 'published') ORDER BY v.created`,
      )
      .all(),
    d
      .prepare(
        `SELECT f.id, f.kind, f.target, f.reason, f.created, u.login,
           (SELECT COUNT(*) FROM flags g WHERE g.kind = f.kind AND g.target = f.target AND g.resolved = 0) AS reports
         FROM flags f LEFT JOIN users u ON u.id = f.user WHERE f.resolved = 0 ORDER BY f.created`,
      )
      .all(),
  ]);
  return json({
    review: review.results.map((r) => ({ ...r, scripts: JSON.parse(r.scripts) })),
    flags: flags.results,
  });
});

export const onRequestPost = handle(async ({ request, env }) => {
  await requireMaintainer(request, env);
  const { action, kind, id, version } = await body(request);
  const d = db(env);
  const t = now();
  const target = Number(id) || 0;
  if (action === "approve" && kind === "mapping") {
    const v = await d
      .prepare("SELECT number FROM versions WHERE mapping = ? AND number = ? AND status = 'review'")
      .bind(target, Number(version) || 0)
      .first();
    if (!v) throw new HttpError(404, "Nothing waiting there.");
    await d.batch([
      d.prepare("UPDATE versions SET status = 'published' WHERE mapping = ? AND number = ?").bind(target, v.number),
      d
        .prepare(
          `UPDATE mappings SET latest = MAX(latest, ?), has_script = 1, updated = ?,
             status = CASE status WHEN 'review' THEN 'published' ELSE status END
           WHERE id = ?`,
        )
        .bind(v.number, t, target),
    ]);
    return json({ approved: true });
  }
  if ((action === "hide" || action === "restore") && (kind === "mapping" || kind === "comment")) {
    const sql =
      kind === "mapping"
        ? action === "hide"
          ? "UPDATE mappings SET status = 'hidden', updated = ? WHERE id = ?"
          : `UPDATE mappings SET updated = ?, status = CASE WHEN latest > 0 THEN 'published' ELSE 'review' END
             WHERE id = ? AND status = 'hidden'`
        : `UPDATE comments SET hidden = ${action === "hide" ? 1 : 0} WHERE id = ?`;
    await d
      .prepare(sql)
      .bind(...(kind === "mapping" ? [t, target] : [target]))
      .run();
    if (action === "hide") {
      await d.prepare("UPDATE flags SET resolved = 1 WHERE kind = ? AND target = ?").bind(kind, target).run();
    }
    return json({ done: action });
  }
  // Skins (the skin gallery) and their comments.
  if ((action === "hide" || action === "restore") && (kind === "skin" || kind === "skin_comment")) {
    const sql =
      kind === "skin"
        ? `UPDATE skins SET status = '${action === "hide" ? "hidden" : "published"}', updated = ? WHERE id = ?`
        : `UPDATE skin_comments SET hidden = ${action === "hide" ? 1 : 0} WHERE id = ?`;
    await d
      .prepare(sql)
      .bind(...(kind === "skin" ? [t, target] : [target]))
      .run();
    if (action === "hide") {
      await d.prepare("UPDATE flags SET resolved = 1 WHERE kind = ? AND target = ?").bind(kind, target).run();
    }
    return json({ done: action });
  }
  if (action === "promote" && kind === "mapping") {
    return json(await promote(env, target, Number(version) || 0));
  }
  if (action === "resolve" && kind === "flag") {
    const f = await d.prepare("SELECT kind, target FROM flags WHERE id = ?").bind(target).first();
    if (!f) throw new HttpError(404, "No such report.");
    await d.prepare("UPDATE flags SET resolved = 1 WHERE kind = ? AND target = ?").bind(f.kind, f.target).run();
    return json({ done: "resolve" });
  }
  throw new HttpError(400, "Unknown moderation action.");
});

async function promote(env, id, number) {
  const token = env.GITHUB_PROMOTE_TOKEN;
  if (!token) throw new HttpError(503, "Promoting isn't set up yet (GITHUB_PROMOTE_TOKEN).");
  const repo = env.GITHUB_PROMOTE_REPO || "openwave-studio/opendj";
  const d = db(env);
  const m = await d
    .prepare(
      `SELECT m.*, u.login FROM mappings m LEFT JOIN users u ON u.id = m.author AND u.deleted = 0
       WHERE m.id = ? AND m.status = 'published'`,
    )
    .bind(id)
    .first();
  if (!m) throw new HttpError(404, "No such published mapping.");
  const v = await d
    .prepare("SELECT file_key, scripts, notes FROM versions WHERE mapping = ? AND number = ? AND status = 'published'")
    .bind(m.id, number || m.latest)
    .first();
  if (!v) throw new HttpError(404, "No such version.");
  const gh = (path, init = {}) =>
    fetch(`https://api.github.com/repos/${repo}${path}`, {
      ...init,
      headers: {
        authorization: `Bearer ${token}`,
        accept: "application/vnd.github+json",
        "user-agent": "opendj.app",
        ...(init.body ? { "content-type": "application/json" } : {}),
      },
    }).then(async (r) => {
      const out = await r.json().catch(() => ({}));
      if (!r.ok) throw new HttpError(502, `GitHub: ${out.message || r.status}`);
      return out;
    });
  const main = await gh("/git/ref/heads/main");
  const branch = `community-mapping-${m.id}-v${number || m.latest}`;
  await gh("/git/refs", { method: "POST", body: JSON.stringify({ ref: `refs/heads/${branch}`, sha: main.object.sha }) });
  const base = v.file_key.slice(0, v.file_key.lastIndexOf("/"));
  const files = [[v.file_key, `${m.controller_name} (${m.name}).opendj-mapping`.replace(/[\/:*?"<>|]/g, "-")]];
  for (const s of JSON.parse(v.scripts)) files.push([`${base}/${s}`, s]);
  for (const [key, name] of files) {
    const obj = await env.MAPPING_FILES.get(key);
    if (!obj) throw new HttpError(404, `The file ${name} is missing.`);
    const bytes = new Uint8Array(await new Response(obj.body).arrayBuffer());
    let bin = "";
    for (const b of bytes) bin += String.fromCharCode(b);
    await gh(`/contents/res/controllers/${encodeURIComponent(name)}`, {
      method: "PUT",
      body: JSON.stringify({ message: `Add community mapping ${m.name} for ${m.controller_name}`, content: btoa(bin), branch }),
    });
  }
  const author = m.login ? `@${m.login}` : "a former user";
  const pr = await gh("/pulls", {
    method: "POST",
    body: JSON.stringify({
      title: `Add community mapping: ${m.name} (${m.controller_name})`,
      head: branch,
      base: "main",
      body: `Promotes community mapping [${m.name}](https://opendj.app/gear/${m.controller}/${m.id}/) by ${author} to the bundled mappings (GPL-2.0-or-later).\n\n${m.description || ""}\n\n${v.notes ? `Release notes: ${v.notes}\n\n` : ""}Check it against the controller's guide and add it to support.json before merging.`,
    }),
  });
  return { pull_request: pr.html_url };
}
