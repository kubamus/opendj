export const STATE_COOKIE = "opendj_github_state";

// Only paths on this site.
export function safeBack(raw) {
  return typeof raw === "string" && /^\/(?![\/\\])[\w\-\/.?=&%#]*$/.test(raw) ? raw : "/gear/";
}
