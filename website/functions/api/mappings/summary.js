// GET /api/mappings/summary: per controller, how many published community
// mappings it has and the best average rating (for the Gear page tiles).

import { db, handle, json } from "./_lib.js";

export const onRequestGet = handle(async ({ env }) => {
  const rows = await db(env)
    .prepare(
      `SELECT controller, MAX(controller_name) AS name, COUNT(*) AS count, MAX(avg) AS best
       FROM (SELECT m.controller, m.controller_name,
               (SELECT AVG(stars) FROM ratings r WHERE r.mapping = m.id) AS avg
             FROM mappings m WHERE m.status = 'published')
       GROUP BY controller`,
    )
    .all();
  const out = {};
  for (const r of rows.results) {
    out[r.controller] = { name: r.name, count: r.count, best: r.best ? Math.round(r.best * 10) / 10 : null };
  }
  return json({ controllers: out }, 200, { "cache-control": "public, max-age=300" });
});
