// GET /api/stars: GitHub star counts for the repositories named in
// apps/apps.json (the /apps/ directory) and credits/credits.json (/credits/),
// as {"owner/name": stars}. The build writes
// the counts into the page when it can reach GitHub; this fills them in when
// it couldn't (GitHub limits unauthenticated calls per address). Cached for
// six hours. Uses env.GITHUB_TOKEN if the Pages project has one.

const TTL = 6 * 60 * 60;

export async function onRequestGet({ request, env, waitUntil }) {
  const cache = caches.default;
  const key = new Request(new URL("/api/stars", request.url).toString());
  const hit = await cache.match(key);
  if (hit) return hit;

  const load = (path) => env.ASSETS.fetch(new URL(path, request.url)).then((r) => (r.ok ? r.json() : {}));
  const [apps, credits] = await Promise.all([load("/apps/apps.json"), load("/credits/credits.json")]);
  const headers = { Accept: "application/vnd.github+json", "User-Agent": "opendj.app" };
  if (env.GITHUB_TOKEN) headers.Authorization = `Bearer ${env.GITHUB_TOKEN}`;
  const items = [...(apps.apps || []), ...(credits.groups || []).flatMap((g) => g.items)];
  const repos = [...new Set(items.map((a) => a.github).filter(Boolean))];
  const counts = {};
  await Promise.all(
    repos.map(async (repo) => {
      const r = await fetch(`https://api.github.com/repos/${repo}`, { headers });
      if (r.ok) counts[repo] = (await r.json()).stargazers_count;
    }),
  );
  const res = new Response(JSON.stringify(counts), {
    headers: { "Content-Type": "application/json", "Cache-Control": `public, max-age=${TTL}` },
  });
  // Only a full answer is kept, so a rate-limited one is retried next time.
  if (Object.keys(counts).length === repos.length) waitUntil(cache.put(key, res.clone()));
  return res;
}
