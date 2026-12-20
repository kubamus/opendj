// The community mapping pages (openspec change add-mapping-directory):
// /gear/<controller>/ lists the official mapping and the community ones;
// /gear/<controller>/<id>/ shows one community mapping. Both pages are
// static (gear/controller.html, gear/mapping.html, served for these
// addresses by _redirects) and filled in from /gear/gear.json and
// /api/mappings (functions/api/mappings).
(() => {
  const $ = (s) => document.querySelector(s);
  const esc = (s) => String(s ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);
  const parts = location.pathname.split("/").filter(Boolean); // gear, controller[, id]
  const slug = parts[1] || "";
  const id = parts[2] || "";
  const back = encodeURIComponent(location.pathname);
  const signIn = `/auth/github/login?back=${back}`;
  const date = (iso) => (iso ? new Date(iso).toLocaleDateString(undefined, { year: "numeric", month: "short", day: "numeric" }) : "");
  const stars = (n) => "★★★★★".slice(0, Math.round(n)) + "☆☆☆☆☆".slice(0, 5 - Math.round(n));
  const who = (a) => (a && a.login
    ? `<span class="who" data-login="${esc(a.login)}">${a.avatar ? `<img src="${esc(a.avatar)}&s=40" alt="" width="20" height="20">` : ""}${esc(a.login)}</span>`
    : '<span class="who">former user</span>');
  const whoLink = (a) => (a && a.login ? `<a href="/gear/by/${encodeURIComponent(a.login)}/">${who(a)}</a>` : who(a));

  async function api(path, opts = {}) {
    const res = await fetch(path, { credentials: "same-origin", ...opts });
    const data = await res.json().catch(() => ({}));
    if (!res.ok) throw Object.assign(new Error(data.error || `Error ${res.status}`), { status: res.status, data });
    return data;
  }
  const send = (path, method, body) =>
    api(path, { method, headers: { "content-type": "application/json" }, body: JSON.stringify(body || {}) });

  const gear = fetch("/gear/gear.json").then((r) => r.json()).catch(() => []);
  let current = null;
  const version = fetch("/gear/version.json").then((r) => r.json()).then((v) => (current = v.version)).catch(() => null);
  // Not checked for two releases (minor ones before 1.0, major ones after).
  const release = (v) => {
    const [a, b] = String(v || "").split(".").map(Number);
    return a >= 1 ? a * 1000 : (b || 0);
  };
  const outdated = (v) => !v || (current && release(current) - release(v) >= 2);
  const oldTag = (v) => (outdated(v) ? '<span class="gtag old" title="Not checked with a recent openDJ">Possibly out of date</span>' : "");
  const me = api("/api/me").catch(() => ({ user: null }));

  function notSetUp(e) {
    return e.status === 503
      ? '<p class="muted">Community mappings are coming soon.</p>'
      : `<p class="muted">The list didn't load (${esc(e.message)}). Refresh to try again.</p>`;
  }

  // --- /gear/<controller>/ ---

  async function controllerPage() {
    const [all] = await Promise.all([gear, version]);
    const g = all.find((c) => c.slug === slug);
    const name = g ? `${g.brand} ${g.name}` : slug.replace(/-/g, " ");
    document.title = `${name} mappings · openDJ`;
    $("#title").textContent = name;
    if (g?.pic) $("#head").insertAdjacentHTML("beforeend", `<img class="ctl-pic" src="${esc(g.pic)}" alt="">`);
    $("#share").href = `/gear/submit/?controller=${encodeURIComponent(slug)}`;
    $("#official").innerHTML = g && g.page
      ? `<a class="mcard official" href="${esc(g.page)}"><div><b>${esc(name)}</b><span class="gtag ${esc(g.status)}">${g.status === "supported" ? "Supported" : g.status === "beta" ? "Beta" : "Included"}</span></div><p>Comes with openDJ and loads by itself when you plug the controller in.</p><span class="ggo">Guide and controls →</span></a>`
      : `<div class="mcard official"><p>${g && g.status === "planned" ? "An official mapping is on the way." : "No official mapping yet."} Community mappings below work today.</p></div>`;
    const tabs = document.querySelectorAll(".tabs button");
    const load = async (sort) => {
      tabs.forEach((t) => t.setAttribute("aria-selected", t.dataset.sort === sort));
      $("#list").innerHTML = '<p class="muted">Loading…</p>';
      try {
        const { mappings } = await api(`/api/mappings?controller=${encodeURIComponent(slug)}&sort=${sort}`);
        $("#list").innerHTML = mappings.length
          ? mappings.map(card).join("")
          : '<p class="muted">No community mappings yet. Made one in the Controller Editor? Share it.</p>';
      } catch (e) {
        $("#list").innerHTML = notSetUp(e);
      }
    };
    tabs.forEach((t) => (t.onclick = () => load(t.dataset.sort)));
    load("top");
  }

  function card(m) {
    const rating = m.rating ? `<span title="${m.rating.count} ratings">${stars(m.rating.average)} ${m.rating.average}</span>` : '<span class="muted">Not rated yet</span>';
    const works = m.works ? `<span>${m.works.yes} works for me${m.works.no ? ` · ${m.works.no} doesn't` : ""}</span>` : "";
    return `<a class="mcard" href="/gear/${esc(m.controller)}/${m.id}/">
      <div><b>${esc(m.name)}</b>${m.has_script ? '<span class="gtag script">Contains a script</span>' : ""}${oldTag(m.checked_with)}</div>
      <p>${esc(m.description) || '<span class="muted">No description.</span>'}</p>
      <div class="mstats">${who(m.author)}${rating}${works}<span>${m.downloads} downloads</span><span>v${m.version}${m.checked_with ? ` · openDJ ${esc(m.checked_with)}` : ""}</span></div>
    </a>`;
  }

  // --- /gear/<controller>/<id>/ ---

  async function mappingPage() {
    const [all, who_] = await Promise.all([gear, me, version]);
    const user = who_.user;
    let d;
    try {
      d = await api(`/api/mappings/${encodeURIComponent(id)}`);
    } catch (e) {
      $("#title").textContent = e.status === 404 ? "No such mapping" : "Mapping";
      $("#body").innerHTML = e.status === 404 ? '<p class="muted">It may have been removed.</p>' : notSetUp(e);
      return;
    }
    const m = d.mapping;
    const g = all.find((c) => c.slug === m.controller);
    document.title = `${m.name} · ${m.controller_name} mapping · openDJ`;
    $("#title").textContent = m.name;
    $("#head .crumbs").innerHTML = `<a href="/gear/">Gear</a> › <a href="/gear/${esc(m.controller)}/">${esc(m.controller_name)}</a>`;
    const latest = d.versions.find((v) => v.number === m.version) || d.versions[0];
    const dl = (n) => `/api/mappings/${m.id}/download?version=${n}`;
    const status = m.status === "published" ? "" : `<p class="note">${{ draft: "Draft: only you can see it.", review: "Waiting for a maintainer to review its script.", hidden: "Hidden." }[m.status] || ""}</p>`;
    $("#body").innerHTML = `${status}
      <div class="map-grid">
        <div>
          <p class="mstats">${whoLink(m.author)}<span>v${m.version}${latest ? ` · ${date(latest.created)}` : ""}</span>${m.checked_with ? `<span>checked with openDJ ${esc(m.checked_with)}</span>` : ""}<span>${m.downloads} downloads</span><span>GPL-2.0-or-later</span></p>
          ${outdated(m.checked_with) ? '<p class="note">Possibly out of date: not checked with a recent openDJ. Reports from DJs on new versions help.</p>' : ""}
          ${m.has_script ? '<p class="note">Contains a script, reviewed by a maintainer. Scripts run without file or network access.</p>' : ""}
          ${m.based_on ? `<p>Based on <a href="/gear/${esc(m.controller)}/${m.based_on.id}/">${esc(m.based_on.name)}</a>.</p>` : ""}
          <p class="desc">${esc(m.description)}</p>
          <div class="actions">
            ${latest ? `<a class="btn btn-primary" href="${dl(latest.number)}">Download</a>` : ""}
            ${latest && latest.scripts.length ? latest.scripts.map((s) => `<a class="btn btn-ghost btn-sm" href="${dl(latest.number)}&file=${encodeURIComponent(s)}">${esc(s)}</a>`).join("") : ""}
            <span id="follow"></span>
            ${user?.role === "maintainer" ? `<span class="maint"><button class="btn btn-ghost btn-sm" type="button" data-mod="promote">Promote to official</button><button class="btn btn-ghost btn-sm" type="button" data-mod="${m.status === "hidden" ? "restore" : "hide"}">${m.status === "hidden" ? "Restore" : "Hide"}</button></span>` : ""}
            ${d.own?.author ? `<a class="btn btn-ghost btn-sm" href="/gear/submit/?version_of=${m.id}">Upload a new version</a>${m.status === "draft" ? '<button class="btn btn-primary btn-sm" id="publish" type="button">Publish</button>' : ""}` : `<a class="btn btn-ghost btn-sm" href="/gear/submit/?based_on=${m.id}" title="Start your own mapping from this one">Make an edit</a>`}
          </div>
          <p class="muted small">In openDJ: Settings › Controllers › Add mapping from file.</p>
          <h2 class="sec">What it changes</h2>
          <div id="changes"><p class="muted">Loading…</p></div>
        </div>
        <aside>
          <div class="box" id="rating"></div>
          <div class="box" id="works"></div>
        </aside>
      </div>
      <h2 class="sec">Versions</h2>
      <ol class="versions">${d.versions.map((v) => `<li><div><b>v${v.number}</b> <span class="muted">${date(v.created)}${v.opendj_version ? ` · openDJ ${esc(v.opendj_version)}` : ""}${v.status !== "published" ? ` · ${esc(v.status)}` : ""}</span> <a href="${dl(v.number)}">Download</a></div>${v.notes ? `<p>${esc(v.notes)}</p>` : ""}<p class="muted small">${v.works.yes} works for me · ${v.works.no} doesn't</p></li>`).join("")}</ol>
      <h2 class="sec">Comments</h2>
      <div id="comments"></div>
      <details class="flag"><summary>Report this mapping</summary><form id="flagMap"><textarea name="reason" maxlength="500" required placeholder="What's wrong with it?"></textarea><button class="btn btn-ghost btn-sm">Send to maintainers</button></form></details>`;
    document.querySelectorAll("[data-mod]").forEach((b) => (b.onclick = async () => {
      try {
        const out = await send("/api/moderate", "POST", { action: b.dataset.mod, kind: "mapping", id: m.id, version: m.version });
        if (out.pull_request) b.outerHTML = `<a class="btn btn-ghost btn-sm" href="${esc(out.pull_request)}">Pull request opened</a>`;
        else location.reload();
      } catch (e) {
        alertIn(b.parentElement, e);
      }
    }));
    const pub = $("#publish");
    if (pub) pub.onclick = async () => {
      try {
        await send(`/api/mappings/${m.id}`, "PATCH", { publish: true });
        location.reload();
      } catch (e) {
        alertIn(pub.parentElement, e);
      }
    };
    drawRating(m, d.own, user);
    drawWorks(m, latest, user);
    drawFollow(m, d.own, user);
    drawComments(m, d.comments, user, who_.turnstile);
    flagForm($("#flagMap"), "mapping", m.id, user);
    drawChanges(m, g);
  }

  function needSignIn(user, what) {
    return user ? "" : `<p class="muted small"><a href="${signIn}">Sign in with GitHub</a> to ${what}.</p>`;
  }

  function drawRating(m, own, user) {
    const box = $("#rating");
    const r = m.rating;
    const mineToRate = user && own && !own.author && m.status === "published";
    box.innerHTML = `<b>Rating</b><p class="big">${r ? `${stars(r.average)} ${r.average}` : "Not rated yet"}</p><p class="muted small">${r ? `${r.count} rating${r.count === 1 ? "" : "s"}` : ""}</p>
      ${mineToRate ? `<div class="rate" role="group" aria-label="Your rating">${[1, 2, 3, 4, 5].map((n) => `<button type="button" data-n="${n}" aria-pressed="${own.stars === n}">${n <= (own.stars || 0) ? "★" : "☆"}</button>`).join("")}</div>` : ""}
      ${needSignIn(user, "rate it")}`;
    box.querySelectorAll(".rate button").forEach((b) => (b.onclick = async () => {
      await send(`/api/mappings/${m.id}/rate`, "POST", { stars: Number(b.dataset.n) }).catch((e) => alertIn(box, e));
      const d = await api(`/api/mappings/${m.id}`);
      drawRating(d.mapping, d.own, user);
    }));
  }

  function drawWorks(m, v, user) {
    const box = $("#works");
    if (!v) return;
    box.innerHTML = `<b>Works for me</b><p class="muted small">On version ${v.number}: ${v.works.yes} yes · ${v.works.no} no</p>
      ${user && m.status === "published" ? `<form class="works"><input name="opendj_version" maxlength="20" placeholder="openDJ version, e.g. 0.9.7"><input name="note" maxlength="200" placeholder="Note (optional)"><div><button class="btn btn-ghost btn-sm" name="yes" value="1">It works</button><button class="btn btn-ghost btn-sm" name="no" value="0">It doesn't</button></div></form>` : ""}
      ${needSignIn(user, "say if it works on your controller")}`;
    const f = box.querySelector("form");
    if (f) f.onsubmit = async (e) => {
      e.preventDefault();
      const ok = e.submitter?.value === "1";
      try {
        await send(`/api/mappings/${m.id}/works`, "POST", { version: v.number, works: ok, opendj_version: f.opendj_version.value, note: f.note.value });
        f.outerHTML = `<p class="small">Thanks, noted that it ${ok ? "works" : "doesn't work"} for you.</p>`;
      } catch (err) {
        alertIn(box, err);
      }
    };
  }

  function drawFollow(m, own, user) {
    const el = $("#follow");
    if (!user || m.status !== "published") return;
    const on = own?.following;
    el.innerHTML = `<button class="btn btn-ghost btn-sm" type="button">${on ? "Following" : "Follow new versions"}</button>`;
    el.querySelector("button").onclick = async () => {
      await send(`/api/mappings/${m.id}/follow`, on ? "DELETE" : "POST").catch(() => {});
      drawFollow(m, { ...own, following: !on }, user);
    };
  }

  function drawComments(m, list, user, sitekey) {
    const box = $("#comments");
    const kids = (p) => list.filter((c) => (c.parent || null) === p);
    const one = (c) => `<li id="c${c.id}"><div class="cmeta">${whoLink(c.author)}<span class="muted small">${date(c.created)}${c.version ? ` · on v${c.version}` : ""}</span></div>
      <p>${c.hidden ? '<span class="muted">Hidden.</span>' : esc(c.body)}</p>
      ${user && !c.hidden ? `<button class="link small" data-reply="${c.id}" type="button">Reply</button> <button class="link small" data-flag="${c.id}" type="button">Report</button>` : ""}
      ${kids(c.id).length ? `<ul>${kids(c.id).map(one).join("")}</ul>` : ""}</li>`;
    box.innerHTML = `${list.length ? `<ul class="comments">${kids(null).map(one).join("")}</ul>` : '<p class="muted">No comments yet.</p>'}
      ${user && m.status === "published" ? `<form id="say" class="say"><input type="hidden" name="parent"><p class="muted small" id="replying" hidden></p><textarea name="body" maxlength="2000" required placeholder="Ask a question or say what you changed"></textarea><div class="ts"></div><button class="btn btn-primary btn-sm">Post</button></form>` : needSignIn(user, "comment")}`;
    const f = $("#say");
    if (!f) return;
    turnstileInto(f.querySelector(".ts"), sitekey);
    box.querySelectorAll("[data-reply]").forEach((b) => (b.onclick = () => {
      f.parent.value = b.dataset.reply;
      $("#replying").hidden = false;
      $("#replying").textContent = "Replying to a comment.";
      f.body.focus();
    }));
    box.querySelectorAll("[data-flag]").forEach((b) => (b.onclick = () => {
      b.outerHTML = `<form class="flagc"><input name="reason" maxlength="500" required placeholder="What's wrong?"><button class="link small">Send</button></form>`;
      box.querySelectorAll(".flagc").forEach((ff) => flagForm(ff, "comment", Number(b.dataset.flag), user));
    }));
    f.onsubmit = async (e) => {
      e.preventDefault();
      try {
        await send(`/api/mappings/${m.id}/comments`, "POST", {
          body: f.body.value,
          parent: f.parent.value ? Number(f.parent.value) : null,
          "cf-turnstile-response": f.querySelector("[name=cf-turnstile-response]")?.value || "",
        });
        const d = await api(`/api/mappings/${m.id}`);
        drawComments(m, d.comments, user, sitekey);
      } catch (err) {
        alertIn(f, err);
      }
    };
  }

  function flagForm(form, kind, target, user) {
    if (!form) return;
    if (!user) {
      form.innerHTML = needSignIn(null, "report it");
      return;
    }
    form.onsubmit = async (e) => {
      e.preventDefault();
      try {
        await send("/api/flag", "POST", { kind, id: target, reason: form.reason.value });
        form.outerHTML = '<p class="small">Thanks, the maintainers will look at it.</p>';
      } catch (err) {
        alertIn(form, err);
      }
    };
  }

  function turnstileInto(el, sitekey) {
    if (!sitekey || !el) return;
    el.innerHTML = `<div class="cf-turnstile" data-sitekey="${esc(sitekey)}" data-theme="dark"></div>`;
    if (!document.querySelector("script[data-turnstile]")) {
      const s = document.createElement("script");
      s.src = "https://challenges.cloudflare.com/turnstile/v0/api.js";
      s.async = true;
      s.dataset.turnstile = "1";
      document.head.appendChild(s);
    } else if (window.turnstile) {
      window.turnstile.render(el.firstChild);
    }
  }

  function alertIn(el, err) {
    el.querySelector(".err")?.remove();
    el.insertAdjacentHTML("beforeend", `<p class="err small">${esc(err.message)}</p>`);
  }

  async function drawChanges(m, g) {
    const box = $("#changes");
    let d;
    try {
      d = await api(`/api/mappings/${m.id}/changes`);
    } catch (e) {
      box.innerHTML = `<p class="muted">${esc(e.message)}</p>`;
      return;
    }
    if (!d.official) {
      box.innerHTML = '<p class="muted">This controller has no official mapping to compare with.</p>';
      return;
    }
    if (!d.changes.length) {
      box.innerHTML = '<p class="muted">The same as the official mapping.</p>';
      return;
    }
    const word = { added: "Added", removed: "Removed", changed: "Changed" };
    const FIRST = 25;
    const rows = d.changes.map((c, i) => `<tr${i >= FIRST ? " hidden" : ""}><td><span class="ch ${c.kind}">${word[c.kind]}</span></td><td>${esc(c.control)}${c.condition ? ` <span class="muted">if ${esc(c.condition)}</span>` : ""}${c.when !== "press" ? ` <span class="muted">${esc(c.when)}</span>` : ""}</td><td>${c.before ? `<s>${esc(c.before)}</s> ` : ""}${c.after ? esc(c.after) : ""}</td></tr>`).join("");
    box.innerHTML = `<div id="pic"></div><p class="muted small">${d.changes.length} change${d.changes.length === 1 ? "" : "s"} from the <a href="${esc(g?.page || "#")}">official mapping</a>.</p>
      <div class="tablewrap"><table class="changes"><thead><tr><th></th><th>Control</th><th>Does</th></tr></thead><tbody>${rows}</tbody></table></div>${d.changes.length > FIRST ? `<button class="link small" id="allChanges" type="button">Show all ${d.changes.length}</button>` : ""}`;
    const more = $("#allChanges");
    if (more) more.onclick = () => { box.querySelectorAll("tr[hidden]").forEach((r) => (r.hidden = false)); more.remove(); };
    if (g?.layout && g.drawing) drawPicture(g, d.changes);
  }

  // The controller's drawing with each changed control ringed.
  async function drawPicture(g, changes) {
    const layout = await fetch(g.layout).then((r) => r.json()).catch(() => null);
    if (!layout) return;
    const msg = (t) => t.split("|").pop().trim().toUpperCase();
    const marks = [];
    for (const c of layout.controls) {
      const hit = changes.find((ch) => ch.midi && (c.midi || []).some((t) => msg(t) === ch.midi.toUpperCase()));
      if (!hit) continue;
      const shape = c.round
        ? `<ellipse cx="${c.x + c.w / 2}" cy="${c.y + c.h / 2}" rx="${c.w / 2 + 7}" ry="${c.h / 2 + 7}"`
        : `<rect x="${c.x - 6}" y="${c.y - 6}" width="${c.w + 12}" height="${c.h + 12}" rx="8"`;
      marks.push(`${shape} class="mark ${hit.kind}"><title>${esc(c.label || hit.control)}: ${esc(hit.kind)}</title>${c.round ? "</ellipse>" : "</rect>"}`);
    }
    if (!marks.length) return;
    const W = layout.width + 60;
    const H = layout.height + 60;
    $("#pic").innerHTML = `<div class="picwrap"><img src="${esc(g.drawing)}" alt=""><svg viewBox="-30 -30 ${W} ${H}" aria-label="Changed controls">${marks.join("")}</svg></div>`;
  }


  // --- /gear/submit/ (?controller=, ?version_of=<id>, ?based_on=<id>) ---

  async function submitPage() {
    const q = new URLSearchParams(location.search);
    const [all, who_] = await Promise.all([gear, me]);
    const body = $("#body");
    if (!who_.user) {
      body.innerHTML = `<p><a class="btn btn-primary" href="${signIn}">Sign in with GitHub</a></p><p class="muted small">Only your GitHub name and picture are kept. Downloading needs no account.</p>`;
      return;
    }
    const versionOf = q.get("version_of");
    const basedOn = q.get("based_on");
    let target = null;
    let base = null;
    try {
      if (versionOf) target = (await api(`/api/mappings/${encodeURIComponent(versionOf)}`)).mapping;
      if (basedOn) base = (await api(`/api/mappings/${encodeURIComponent(basedOn)}`)).mapping;
    } catch (e) {
      body.innerHTML = `<p class="err">${esc(e.message)}</p>`;
      return;
    }
    if (target) {
      $("#title").textContent = `New version of ${target.name}`;
      $("#lede").textContent = "Upload the changed file and say what changed. Ratings stay; works-for-me reports start over for the new version.";
    } else if (base) {
      $("#title").textContent = `Make an edit of ${base.name}`;
      $("#lede").innerHTML = `Download <a href="/api/mappings/${base.id}/download">${esc(base.name)}</a>, add it in openDJ (Settings › Controllers › Add mapping from file), change it in the Controller Editor, export it and upload it here. Your page links back to it.`;
    }
    const pick = q.get("controller") || base?.controller || "";
    const options = all
      .filter((c) => !c.hid)
      .sort((a, b) => `${a.brand} ${a.name}`.localeCompare(`${b.brand} ${b.name}`))
      .map((c) => `<option value="${esc(c.slug)}" ${c.slug === pick ? "selected" : ""}>${esc(c.brand)} ${esc(c.name)}</option>`)
      .join("");
    body.innerHTML = `<form id="up" class="upform">
      <label>Mapping file <span class="muted small">.opendj-mapping or Mixxx .midi.xml, up to 512 KB</span><input type="file" name="file" accept=".opendj-mapping,.xml,.json" required></label>
      <label>Script files <span class="muted small">only if the mapping names .js files</span><input type="file" name="scripts" accept=".js" multiple></label>
      ${target ? "" : `<label>Controller<select name="controller" required><option value="">Pick one…</option>${options}<option value="other">Not listed…</option></select></label>
      <label id="otherRow" hidden>Controller name <span class="muted small">brand and model</span><input name="controller_name" maxlength="80"></label>
      <label>Name<input name="name" maxlength="80" placeholder="From the file if left empty"></label>
      <label>Description <span class="muted small" id="left">500 left</span><textarea name="description" maxlength="500" placeholder="What it does differently and who it's for"></textarea></label>`}
      <label>${target ? "What changed" : "Release notes"} <span class="muted small">optional</span><textarea name="notes" maxlength="2000"></textarea></label>
      <label>Tested with openDJ<input name="opendj_version" maxlength="20" placeholder="e.g. 0.9.7"></label>
      <p class="muted small">Shared mappings are licensed GPL-2.0-or-later, like the ones that come with openDJ, so a good one can become official. Mappings with scripts appear after a maintainer reviews them.</p>
      <div class="ts"></div>
      <div class="actions"><button class="btn btn-ghost" name="action" value="check">Check</button>${target ? "" : '<button class="btn btn-ghost" name="action" value="draft">Save as draft</button>'}<button class="btn btn-primary" name="action" value="publish">Publish</button></div>
      <div id="report"></div>
    </form>`;
    const f = $("#up");
    turnstileInto(f.querySelector(".ts"), who_.turnstile);
    if (f.controller) {
      f.controller.onchange = () => ($("#otherRow").hidden = f.controller.value !== "other");
      f.description.oninput = () => ($("#left").textContent = `${500 - f.description.value.length} left`);
    }
    f.onsubmit = async (e) => {
      e.preventDefault();
      const data = new FormData(f);
      data.set("action", e.submitter?.value || "publish");
      if (f.controller) {
        if (f.controller.value === "other") {
          data.set("controller", "");
        } else {
          const g = all.find((c) => c.slug === f.controller.value);
          data.set("controller_name", g ? `${g.brand} ${g.name}` : "");
        }
      }
      if (base) data.set("based_on", base.id);
      const url = target ? `/api/mappings/${target.id}/versions` : "/api/mappings";
      $("#report").innerHTML = '<p class="muted">Checking…</p>';
      try {
        const out = await api(url, { method: "POST", body: data });
        if (data.get("action") === "check") {
          $("#report").innerHTML = report(out.report, out.missing);
          return;
        }
        location.href = `/gear/${encodeURIComponent(target?.controller || out.controller)}/${out.id}/`;
      } catch (err) {
        $("#report").innerHTML = err.data?.report ? report(err.data.report, []) : `<p class="err">${esc(err.message)}</p>`;
      }
      window.turnstile?.reset();
    };
  }

  function report(r, missing) {
    const issues = r.issues || [];
    const head = r.ok
      ? `<p class="ok">Ready to publish: ${r.rows ?? 0} rows, ${r.lights ?? 0} lights, ${r.modifiers ?? 0} modifiers.</p>`
      : '<p class="err">It has errors, so it can\'t be published yet.</p>';
    const miss = missing?.length ? `<p class="err small">Add these script files: ${missing.map(esc).join(", ")}</p>` : "";
    return `<div class="box">${head}${miss}${issues.length ? `<ul class="issues">${issues.map((i) => `<li class="${esc(i.level)}"><b>${esc(i.level)}</b> ${i.path ? `<code>${esc(i.path)}</code> ` : ""}${esc(i.message)}</li>`).join("")}</ul>` : ""}</div>`;
  }

  // --- /gear/by/<login>/ and /gear/me/ ---

  async function peoplePage() {
    await version;
    const body = $("#body");
    if (parts[1] === "me") {
      const d = await me;
      if (!d.user) {
        $("#title").textContent = "Your mappings";
        body.innerHTML = `<p><a class="btn btn-primary" href="${signIn}">Sign in with GitHub</a></p>`;
        return;
      }
      $("#title").textContent = "Your mappings";
      const st = { draft: "Draft", review: "Waiting for review", published: "Published", hidden: "Hidden" };
      body.innerHTML = `<p class="mstats">${who(d.user)}<a href="/gear/by/${esc(d.user.login)}/">Your public page</a><a href="/gear/submit/">Share a mapping</a>${d.user.role === "maintainer" ? '<a href="/gear/moderate/">Maintainer queue</a>' : ""}</p>
        <h2 class="sec">Shared</h2>${d.mappings.length ? d.mappings.map((m) => `<a class="mcard" href="/gear/${esc(m.controller)}/${m.id}/"><div><b>${esc(m.name)}</b><span class="gtag">${st[m.status] || esc(m.status)}</span></div><p class="muted small">v${m.latest} · ${date(m.updated)}</p></a>`).join("") : '<p class="muted">Nothing yet.</p>'}
        <h2 class="sec">Following</h2>${d.follows.length ? d.follows.map((m) => `<a class="mcard" href="/gear/${esc(m.controller)}/${m.id}/"><div><b>${esc(m.name)}</b></div><p class="muted small">Latest v${m.latest} · ${date(m.updated)}</p></a>`).join("") : '<p class="muted">Follow a mapping to see its new versions here.</p>'}
        <h2 class="sec">Account</h2><div class="actions"><button class="btn btn-ghost btn-sm" id="signOut" type="button">Sign out</button><button class="btn btn-ghost btn-sm" id="del" type="button">Delete my account</button></div>
        <p class="muted small">Deleting removes your ratings, reports, comments and follows. Your shared mappings stay as "former user".</p>`;
      $("#signOut").onclick = async () => {
        await fetch("/auth/logout", { method: "POST" });
        location.href = "/gear/";
      };
      $("#del").onclick = async (e) => {
        if (e.target.dataset.sure !== "1") {
          e.target.dataset.sure = "1";
          e.target.textContent = "Click again to delete";
          return;
        }
        await send("/api/me", "DELETE");
        location.href = "/gear/";
      };
      return;
    }
    const login = decodeURIComponent(parts[2] || "");
    document.title = `${login} · mappings · openDJ`;
    $("#title").textContent = login;
    try {
      const d = await api(`/api/mappings?author=${encodeURIComponent(login)}&sort=recent`);
      if (!d.author) {
        body.innerHTML = '<p class="muted">No such person here.</p>';
        return;
      }
      body.innerHTML = `<p class="mstats">${who(d.author)}<span>Member since ${date(d.author.since)}</span><span>${d.author.downloads} downloads</span><a href="https://github.com/${encodeURIComponent(d.author.login)}">GitHub</a></p>
        ${d.mappings.length ? d.mappings.map(card).join("") : '<p class="muted">No published mappings yet.</p>'}`;
    } catch (e) {
      body.innerHTML = notSetUp(e);
    }
  }

  // --- /gear/moderate/ (maintainers) ---

  async function moderatePage() {
    $("#title").textContent = "Maintainer queue";
    const body = $("#body");
    let d;
    try {
      d = await api("/api/moderate");
    } catch (e) {
      body.innerHTML = e.status === 401 ? `<p><a class="btn btn-primary" href="${signIn}">Sign in with GitHub</a></p>` : `<p class="muted">${esc(e.message)}</p>`;
      return;
    }
    const act = (o) => `data-act='${esc(JSON.stringify(o))}'`;
    const dl = (r) => `/api/mappings/${r.id}/download?version=${r.number}`;
    body.innerHTML = `<h2 class="sec">Scripts to review</h2>
      ${d.review.length ? d.review.map((r) => `<div class="mcard"><div><b><a href="/gear/x/${r.id}/">${esc(r.name)}</a></b><span class="muted small">${esc(r.controller_name)} · v${r.number} · ${esc(r.login || "former user")} · ${date(r.created)}</span></div>
        <p class="actions"><a class="btn btn-ghost btn-sm" href="${dl(r)}">Mapping</a>${r.scripts.map((s) => `<a class="btn btn-ghost btn-sm" href="${dl(r)}&file=${encodeURIComponent(s)}">${esc(s)}</a>`).join("")}
        <button class="btn btn-primary btn-sm" ${act({ action: "approve", kind: "mapping", id: r.id, version: r.number })}>Approve</button>
        <button class="btn btn-ghost btn-sm" ${act({ action: "hide", kind: "mapping", id: r.id })}>Hide</button></p></div>`).join("") : '<p class="muted">Nothing waiting.</p>'}
      <h2 class="sec">Reports</h2>
      ${d.flags.length ? d.flags.map((f) => `<div class="mcard"><div><b>${esc(f.kind)} ${f.target}</b><span class="muted small">${f.reports} report${f.reports === 1 ? "" : "s"} · ${esc(f.login || "former user")} · ${date(f.created)}</span></div><p>${esc(f.reason)}</p>
        <p class="actions">${f.kind === "mapping" ? `<a class="btn btn-ghost btn-sm" href="/gear/x/${f.target}/">Open</a>` : ""}
        <button class="btn btn-ghost btn-sm" ${act({ action: "hide", kind: f.kind, id: f.target })}>Hide it</button>
        <button class="btn btn-ghost btn-sm" ${act({ action: "resolve", kind: "flag", id: f.id })}>Nothing wrong</button></p></div>`).join("") : '<p class="muted">No open reports.</p>'}`;
    body.querySelectorAll("[data-act]").forEach((b) => (b.onclick = async () => {
      try {
        await send("/api/moderate", "POST", JSON.parse(b.dataset.act));
        moderatePage();
      } catch (e) {
        alertIn(b.parentElement, e);
      }
    }));
  }

  ({ mapping: mappingPage, submit: submitPage, people: peoplePage, moderate: moderatePage }[document.body.dataset.page] || controllerPage)();
})();
