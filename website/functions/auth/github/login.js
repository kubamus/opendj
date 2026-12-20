// GET /auth/github/login?back=/gear/...: off to GitHub to sign in to the
// mapping directory. Asks for no scopes: only the public profile is read.
// The one-off state and where to come back to ride in a short cookie.

import { cookie, sign } from "../../api/mappings/_lib.js";
import { STATE_COOKIE, safeBack } from "./_shared.js";

export async function onRequestGet({ request, env }) {
  const url = new URL(request.url);
  if (!env.GITHUB_CLIENT_ID || !env.SESSION_SECRET) {
    return new Response("GitHub sign-in isn't set up on opendj.app yet.", { status: 503 });
  }
  const state = crypto.randomUUID();
  const back = safeBack(url.searchParams.get("back"));
  const to = new URL("https://github.com/login/oauth/authorize");
  to.searchParams.set("client_id", env.GITHUB_CLIENT_ID);
  to.searchParams.set("redirect_uri", `${url.origin}/auth/github/callback`);
  to.searchParams.set("state", state);
  to.searchParams.set("allow_signup", "true");
  const signed = await sign(env.SESSION_SECRET, `${state}|${back}`);
  return new Response(null, {
    status: 302,
    headers: {
      location: to.toString(),
      "set-cookie": cookie(STATE_COOKIE, signed, 600, "/auth/github"),
      "cache-control": "no-store",
    },
  });
}
