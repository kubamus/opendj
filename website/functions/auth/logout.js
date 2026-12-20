// POST /auth/logout: signs out of the mapping directory.

import { SESSION_COOKIE, cookie } from "../api/mappings/_lib.js";

export function onRequestPost({ request }) {
  const origin = request.headers.get("origin");
  if (origin && origin !== new URL(request.url).origin) return new Response(null, { status: 403 });
  return new Response(null, { status: 204, headers: { "set-cookie": cookie(SESSION_COOKIE, "", 0) } });
}
