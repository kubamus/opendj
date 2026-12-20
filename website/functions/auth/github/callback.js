// GET /auth/github/callback?code=...&state=...: swaps the code for a token,
// reads the public profile (id, login, avatar), keeps those, forgets the
// token and signs the user in with a cookie.

import { cookie, isMaintainerLogin, now, sessionCookie, readCookie, unsign } from "../../api/mappings/_lib.js";
import { STATE_COOKIE, safeBack } from "./_shared.js";

const page = (status, message) =>
  new Response(message, { status, headers: { "content-type": "text/plain; charset=utf-8", "cache-control": "no-store" } });

export async function onRequestGet({ request, env }) {
  const url = new URL(request.url);
  if (!env.GITHUB_CLIENT_ID || !env.GITHUB_CLIENT_SECRET || !env.SESSION_SECRET || !env.MAPPINGS_DB) {
    return page(503, "GitHub sign-in isn't set up on opendj.app yet.");
  }
  const raw = readCookie(request, STATE_COOKIE);
  const value = raw && (await unsign(env.SESSION_SECRET, raw));
  const [state, back] = value ? value.split("|") : [];
  if (!state || state !== url.searchParams.get("state")) {
    return page(400, "This sign-in has expired. Start again from opendj.app.");
  }
  const code = url.searchParams.get("code");
  if (!code) return redirect(safeBack(back), null);
  const tokenRes = await fetch("https://github.com/login/oauth/access_token", {
    method: "POST",
    headers: { accept: "application/json", "content-type": "application/json" },
    body: JSON.stringify({
      client_id: env.GITHUB_CLIENT_ID,
      client_secret: env.GITHUB_CLIENT_SECRET,
      code,
      redirect_uri: `${url.origin}/auth/github/callback`,
    }),
  });
  const token = (await tokenRes.json().catch(() => ({}))).access_token;
  if (!token) return page(502, "GitHub didn't sign you in. Try again.");
  const userRes = await fetch("https://api.github.com/user", {
    headers: { authorization: `Bearer ${token}`, accept: "application/vnd.github+json", "user-agent": "opendj.app" },
  });
  const gh = await userRes.json().catch(() => ({}));
  if (!userRes.ok || !Number.isInteger(gh.id) || typeof gh.login !== "string") {
    return page(502, "GitHub didn't share your profile. Try again.");
  }
  const role = isMaintainerLogin(env, gh.login) ? "maintainer" : "user";
  await env.MAPPINGS_DB.prepare(
    `INSERT INTO users (id, login, avatar, role, created) VALUES (?, ?, ?, ?, ?)
     ON CONFLICT (id) DO UPDATE SET login = excluded.login, avatar = excluded.avatar,
       role = excluded.role, deleted = 0`,
  )
    .bind(gh.id, gh.login, String(gh.avatar_url || "").slice(0, 300), role, now())
    .run();
  return redirect(safeBack(back), await sessionCookie(env, gh.id));
}

function redirect(to, session) {
  const headers = new Headers({ location: to, "cache-control": "no-store" });
  headers.append("set-cookie", cookie(STATE_COOKIE, "", 0, "/auth/github"));
  if (session) headers.append("set-cookie", session);
  return new Response(null, { status: 302, headers });
}
