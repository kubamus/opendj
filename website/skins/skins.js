// The skin gallery pages (openspec change add-skin-gallery): /skins/ lists
// skins, /skins/<slug>/ shows one and /skins/submit/ shares one. The pages
// are static (skins/index.html, skin.html, submit.html, served for these
// addresses by _redirects) and filled in from /api/skins
// (functions/api/skins). Every preview is drawn from the skin's colours.
(() => {
  const $ = (s) => document.querySelector(s);
  const esc = (s) => String(s ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);

  // What a skin brings, for its page: colours and style always, then its
  // icons, control faces and fonts (add-skin-assets) and layouts
  // (add-skin-layouts).
  const layers = (a) => {
    const out = ["Colors", "Style"];
    if (a?.icons?.length) out.push(`Icons (${a.icons.length})`);
    if (a?.faces?.length) out.push(`Control faces (${a.faces.length})`);
    const f = [a?.fonts?.ui, a?.fonts?.numbers].filter(Boolean);
    if (f.length && a.fonts.files?.length) out.push(`Fonts (${[...new Set(f)].join(", ")})`);
    if (a?.layouts?.length) out.push(`Layouts (${a.layouts.length})`);
    return out.join(" · ");
  };
  const page = document.body.dataset.page;
  const date = (iso) => (iso ? new Date(iso).toLocaleDateString(undefined, { year: "numeric", month: "short", day: "numeric" }) : "");
  const count = (n) => (n >= 1000 ? `${(n / 1000).toFixed(1)}K` : String(n || 0));
  const signIn = () => `/auth/github/login?back=${encodeURIComponent(location.pathname + location.search)}`;
  const TAGS = { dark: "Dark", light: "Light", "high-contrast": "High contrast", daylight: "Booth / daylight", "color-blind": "Color-blind safe", studio: "openDJ Studio" };
  const BASE_LAYOUTS = { "2-deck": "2-Deck", player: "Player", "4-deck": "4-Deck", lite: "Lite" };
  const BASE_NAMES = {
    background: "Background", panel: "Panel", raised: "Raised", line: "Line", text: "Text", "muted-text": "Muted text",
    accent: "Accent", cue: "Cue", "deck-1": "Deck 1", "deck-2": "Deck 2", "deck-3": "Deck 3", "deck-4": "Deck 4",
    good: "Good", warning: "Warning", danger: "Danger", selection: "Selection", "waveform-bg": "Waveform bg",
  };

  async function api(path, opts = {}) {
    const res = await fetch(path, { credentials: "same-origin", ...opts });
    const data = await res.json().catch(() => ({}));
    if (!res.ok) throw Object.assign(new Error(data.error || `Error ${res.status}`), { status: res.status, data });
    return data;
  }
  const send = (path, method, body) =>
    api(path, { method, headers: { "content-type": "application/json" }, body: JSON.stringify(body || {}) });
  const me = api("/api/me").catch(() => ({ user: null }));

  // A scheme's colours as the preview's CSS variables.
  function vars(s) {
    const p = s.preview || {};
    const r = Math.max(0, (s.style?.radius ?? 6) * (s.style?.roundness ?? 1) * 0.6);
    return `--b:${p.background};--p:${p.panel};--l:${p.border};--row:${p["panel-raised"] || p.card};--a:${p.accent};--d:${p.deck1};--d2:${p.deck2};--x:${p.text};--r:${r.toFixed(1)}px`;
  }
  // A skin's picture shows behind the preview's decks, as in the app.
  const picture = (s) => (/^data:image\/jpeg;base64,[A-Za-z0-9+/=]+$/.test(s.picture || "") ? `;--pic:url(${s.picture})` : "");
  const preview = (s) =>
    `<div class="pv${picture(s) ? " pic" : ""}" style="${esc(vars(s) + picture(s))}" aria-hidden="true"><div class="tb"><i></i><i></i><i></i></div><div class="decks"><div class="dk"><div class="t"></div><div class="w"></div><div class="pads"><i></i><i></i><i></i><i></i></div></div><div class="mx"><i></i><i></i></div><div class="dk r"><div class="t"></div><div class="w"></div><div class="pads"><i></i><i></i><i></i><i></i></div></div></div><div class="ov"></div><div class="lib"><i></i><i class="s"></i><i></i><i></i><i></i></div></div>`;
  const swatch = (s) => {
    const p = s.preview || {};
    return `<div class="sw">${[p.background, p.panel, p.accent, p.deck1, p.deck2, p.text].map((c) => `<i style="background:${esc(c)}"></i>`).join("")}</div>`;
  };
  const tags = (list) => `<div class="sk-tags">${list.map((t) => `<span class="sk-tag">${esc(TAGS[t] || t)}</span>`).join("")}</div>`;
  const notSetUp = (e) =>
    e.status === 503 ? "The skin gallery opens soon." : `The list didn't load (${esc(e.message)}). Refresh to try again.`;

  // --- /skins/ ---

  function card(s) {
    const first = s.look[0] || {};
    const rating = s.rating ? `<span class="star">★</span> ${s.rating.average} · ` : "";
    return `<a class="sk-card" href="/skins/${esc(s.slug)}/">${preview(first)}${swatch(first)}<div class="cb">
      <h3>${esc(s.name)}</h3><p>${esc(s.description)}</p>${tags(s.chips?.length ? s.chips : s.tags)}
      <div class="sk-meta"><span>${esc(s.author.login || "former user")}</span><span>${rating}⤓ ${count(s.downloads)}</span></div></div></a>`;
  }

  function listPage() {
    const params = new URLSearchParams(location.search);
    let q = params.get("q") || "";
    let tag = params.get("tag") || "";
    let sort = params.get("sort") || "stars";
    const search = $("#q");
    search.value = q;
    $("#sort").value = sort;
    const chips = document.querySelectorAll(".chip");
    const load = async () => {
      chips.forEach((c) => c.setAttribute("aria-pressed", c.dataset.tag === tag));
      const qs = new URLSearchParams({ ...(q && { q }), ...(tag && { tag }), ...(sort !== "stars" && { sort }) });
      history.replaceState(null, "", `/skins/${qs.toString() ? `?${qs}` : ""}`);
      try {
        const { skins } = await api(`/api/skins?${qs}`);
        $("#grid").innerHTML = skins.length
          ? skins.map(card).join("")
          : `<p class="sk-empty">${q || tag ? "No skins match." : "No skins yet. Share the first one."}</p>`;
      } catch (e) {
        $("#grid").innerHTML = `<p class="sk-empty">${notSetUp(e)}</p>`;
      }
    };
    let timer = 0;
    search.oninput = () => {
      clearTimeout(timer);
      timer = setTimeout(() => ((q = search.value.trim()), load()), 250);
    };
    chips.forEach((c) => (c.onclick = () => ((tag = c.dataset.tag), load())));
    $("#sort").onchange = (e) => ((sort = e.target.value), load());
    load();
  }

  // --- /skins/<slug>/ ---

  async function skinPage() {
    const slug = location.pathname.split("/").filter(Boolean)[1] || "";
    const [who] = await Promise.all([me]);
    const user = who.user;
    let d;
    try {
      d = await api(`/api/skins/${encodeURIComponent(slug)}`);
    } catch (e) {
      $("#title").textContent = e.status === 404 ? "No such skin" : "Couldn't load the skin";
      $("#body").innerHTML = `<p class="muted">${e.status === 404 ? 'It may have been taken down. <a href="/skins/">All skins</a>' : notSetUp(e)}</p>`;
      return;
    }
    const s = d.skin;
    const latest = d.versions[0] || { warnings: [], schemes: [] };
    const a = latest.assets;
    const pics = Object.entries(a?.icon_pictures || {});
    document.title = `${s.name} · Skins · openDJ`;
    $("#title").textContent = s.name;
    const first = s.look[0] || {};
    $("#icon").innerHTML = ["background", "accent", "deck1", "deck2"].map((k) => `<i style="background:${esc(first.preview?.[k])}"></i>`).join("");
    $("#desc").textContent = s.description;
    $("#sub").textContent = `Skin by ${s.author.login || "a former user"} · ${s.look.length} scheme${s.look.length === 1 ? "" : "s"}: ${s.look.map((x) => x.name).join(", ")}`;
    const comments = d.comments.filter((c) => !c.hidden);
    $("#tab-stars").textContent = `Stars & comments (${comments.length})`;
    const download = `/api/skins/${encodeURIComponent(s.slug)}/download`;
    const size = latest.size ? ` · ${Math.max(1, Math.round(latest.size / 1024))} KB` : "";
    const checks = [];
    checks.push(`<li class="ok">✓ Valid for skin API ${latest.skin_api || 1}</li>`);
    const low = latest.schemes.flatMap((x) => x.low_contrast.map((l) => `${x.name}: ${l.text} on ${l.on} ${l.ratio}:1`));
    checks.push(low.length ? `<li class="warn" title="${esc(low.join("\n"))}">! Some text under 4.5:1 contrast (${low.length})</li>` : '<li class="ok">✓ Text contrast 4.5:1 or more</li>');
    for (const w of latest.warnings.filter((w) => !/under 4\.5/.test(w))) checks.push(`<li class="warn">! ${esc(w)}</li>`);
    $("#body").innerHTML = `
      <div id="p-about" class="sk-panel"><div class="sk-cols"><div>
        <div class="sk-big" id="big">${preview(first)}</div>
        <div class="sk-thumbs">${s.look.map((x, i) => `<button type="button" data-i="${i}" aria-pressed="${i === 0}" title="${esc(x.name)}">${preview(x)}</button>`).join("")}</div>
        <div class="sk-box"><h4>Base colors <span class="muted small" id="pal-name">${esc(first.name || "")}</span></h4><div class="pal" id="pal"></div></div>
        ${pics.length ? `<div class="sk-box"><h4>Icons <span class="muted small">${a.icons.length > pics.length ? `${pics.length} of ${a.icons.length}` : a.icons.length}</span></h4><div class="sk-icons">${pics.map(([n, svg]) => `<figure title="${esc(n)}"><img alt="" src="data:image/svg+xml,${esc(encodeURIComponent(svg))}"><figcaption>${esc(n)}</figcaption></figure>`).join("")}</div></div>` : ""}
        ${a?.layouts?.length ? `<div class="sk-box"><h4>Layouts</h4><ul class="sk-layouts">${a.layouts.map((l) => `<li><b>${esc(l.name)}</b> <span class="muted small">from ${esc(BASE_LAYOUTS[l.base] || l.base)}${l.options.length ? ` · options: ${esc(l.options.join(", "))}` : ""}</span></li>`).join("")}</ul></div>` : ""}
        <div class="sk-box"><h4>Checks</h4><ul class="checks">${checks.join("")}</ul></div>
        ${s.description ? `<div class="sk-box"><h4>About</h4><p>${esc(s.description)}</p></div>` : ""}
      </div>
      <aside class="sk-side">
        <div class="act">
          ${s.tags.includes("studio")
            ? `<p class="muted small">A skin for openDJ Studio: download it into openDJ's Skins folder, then pick it in Studio's Skin menu.</p>`
            : `<a class="btn btn-primary" href="opendj://skin/${esc(s.slug)}">Open in openDJ</a>`}
          <a class="btn btn-ghost" href="${download}">Download .opendjskin${size}</a>
        </div>
        <div class="kv">
          ${s.chips?.length ? `<div><span>Brings</span>${tags(s.chips)}</div>` : ""}
          <div><span>Author</span>${s.author.login ? `<a href="/skins/?q=${encodeURIComponent(s.author.login)}">${esc(s.author.login)}</a>` : "former user"}</div>
          <div><span>Stars</span>${s.rating ? `<span class="star">★</span> ${s.rating.average} (${s.rating.count})` : "Not rated yet"}</div>
          <div><span>Version</span>${esc(s.version)}</div>
          <div><span>Updated</span>${date(s.updated)}</div>
          <div><span>Published</span>${date(s.created)}</div>
          <div><span>Downloads</span>${s.downloads}</div>
          <div><span>Works with</span>openDJ 1.0 and later</div>
          <div><span>Skin API</span>${latest.skin_api || 1}</div>
          <div class="full"><span>Layers</span>${esc(layers(a))}</div>
          <div class="full"><span>Licence</span>${esc(s.license)}</div>
          <div class="full"><span>Report a problem</span><form id="flag" class="flagc"><input name="reason" maxlength="500" required placeholder="What's wrong?" list="flag-reasons"><datalist id="flag-reasons"><option value="Not theirs to share: the picture or logo is someone else's"><option value="Doesn't load or looks broken"><option value="Copies another app's look"></datalist> <button class="link small">Send</button></form></div>
          ${own(d, user) ? `<div class="full"><span>Yours</span>Share a new version by uploading it with a higher version in skin.toml. <button class="link small" id="remove" type="button">Take it down</button></div>` : ""}
          ${user?.role === "maintainer" ? `<div class="full"><span>Maintainer</span><button class="link small" id="mod" type="button">${s.status === "hidden" ? "Restore" : "Hide"}</button></div>` : ""}
        </div>
      </aside></div></div>
      <div id="p-new" class="sk-panel" hidden>${latest.notes ? `<p>${esc(latest.notes)}</p>` : '<p class="muted">No notes for this version.</p>'}</div>
      <div id="p-stars" class="sk-panel" hidden><div id="rate"></div><div id="comments"></div></div>
      <div id="p-versions" class="sk-panel" hidden><ol class="versions">${d.versions.map((v) => `<li><div><b>${esc(v.version || `#${v.number}`)}</b> <span class="muted">${date(v.created)}</span> <a href="${download}?number=${v.number}">Download</a></div>${v.notes ? `<p>${esc(v.notes)}</p>` : ""}</li>`).join("")}</ol></div>`;
    const pal = (x) => {
      $("#pal-name").textContent = s.look.length > 1 ? x.name : "";
      $("#pal").innerHTML = Object.entries(BASE_NAMES)
        .filter(([k]) => x.bases?.[k])
        .map(([k, n]) => `<div><i style="background:${esc(x.bases[k])}"></i><b>${n}</b>${esc(x.bases[k])}</div>`)
        .join("");
    };
    pal(first);
    document.querySelectorAll(".sk-thumbs button").forEach((b) => (b.onclick = () => {
      const x = s.look[Number(b.dataset.i)];
      document.querySelectorAll(".sk-thumbs button").forEach((o) => o.setAttribute("aria-pressed", o === b));
      $("#big").innerHTML = preview(x);
      pal(x);
    }));
    document.querySelectorAll(".sk-tabs button").forEach((t) => (t.onclick = () => {
      document.querySelectorAll(".sk-tabs button").forEach((o) => o.setAttribute("aria-selected", o === t));
      document.querySelectorAll(".sk-panel").forEach((p) => (p.hidden = p.id !== t.dataset.panel));
    }));
    flagForm($("#flag"), "skin", s.id, user);
    drawRate(s, d.own, user);
    drawComments(s, d.comments, user, who.turnstile);
    if ($("#remove")) $("#remove").onclick = async () => {
      if (!confirm("Take this skin down from the gallery?")) return;
      await send(`/api/skins/${s.slug}`, "DELETE").catch((e) => alert(e.message));
      location.href = "/skins/";
    };
    if ($("#mod")) $("#mod").onclick = async () => {
      await send("/api/moderate", "POST", { action: s.status === "hidden" ? "restore" : "hide", kind: "skin", id: s.id }).catch((e) => alert(e.message));
      location.reload();
    };
  }

  const own = (d, user) => user && d.own?.author;
  const needSignIn = (user, what) => (user ? "" : `<p class="muted small"><a href="${signIn()}">Sign in with GitHub</a> to ${what}.</p>`);

  function drawRate(s, ownData, user) {
    const el = $("#rate");
    if (!user || ownData?.author || s.status !== "published") {
      el.innerHTML = needSignIn(user, "star it");
      return;
    }
    const mine = ownData?.stars || 0;
    el.innerHTML = `<p>Your stars: ${[1, 2, 3, 4, 5].map((n) => `<button class="link star" type="button" data-n="${n}" aria-label="${n} stars">${n <= mine ? "★" : "☆"}</button>`).join("")}</p>`;
    el.querySelectorAll("[data-n]").forEach((b) => (b.onclick = async () => {
      const n = Number(b.dataset.n);
      await send(`/api/skins/${s.slug}/rate`, "POST", { stars: n }).catch((e) => alert(e.message));
      drawRate(s, { ...ownData, stars: n }, user);
    }));
  }

  function drawComments(s, list, user, sitekey) {
    const box = $("#comments");
    const kids = (p) => list.filter((c) => (c.parent || null) === p);
    const one = (c) => `<li><div class="cmeta"><b>${esc(c.author.login || "former user")}</b> <span class="muted small">${date(c.created)}</span></div>
      <p>${c.hidden ? '<span class="muted">Hidden.</span>' : esc(c.body)}</p>
      ${user && !c.hidden ? `<button class="link small" data-reply="${c.id}" type="button">Reply</button>` : ""}
      ${kids(c.id).length ? `<ul>${kids(c.id).map(one).join("")}</ul>` : ""}</li>`;
    box.innerHTML = `${list.length ? `<ul class="comments">${kids(null).map(one).join("")}</ul>` : '<p class="muted">No comments yet.</p>'}
      ${user && s.status === "published" ? `<form id="say" class="say"><input type="hidden" name="parent"><textarea name="body" maxlength="2000" required placeholder="Say what you like or ask the author"></textarea><div class="ts"></div><button class="btn btn-primary btn-sm">Post</button></form>` : needSignIn(user, "comment")}`;
    const f = $("#say");
    if (!f) return;
    turnstileInto(f.querySelector(".ts"), sitekey);
    box.querySelectorAll("[data-reply]").forEach((b) => (b.onclick = () => ((f.parent.value = b.dataset.reply), f.body.focus())));
    f.onsubmit = async (e) => {
      e.preventDefault();
      try {
        await send(`/api/skins/${s.slug}/comments`, "POST", {
          body: f.body.value,
          parent: f.parent.value ? Number(f.parent.value) : null,
          "cf-turnstile-response": f.querySelector("[name=cf-turnstile-response]")?.value || "",
        });
        const d = await api(`/api/skins/${s.slug}`);
        drawComments(s, d.comments, user, sitekey);
      } catch (err) {
        alertIn(f, err);
      }
    };
  }

  function flagForm(form, kind, target, user) {
    if (!form) return;
    if (!user) {
      form.outerHTML = `<a href="${signIn()}">Sign in to report it</a>`;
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

  function alertIn(el, err) {
    let p = el.querySelector(".err");
    if (!p) {
      p = document.createElement("p");
      p.className = "err small";
      el.appendChild(p);
    }
    p.textContent = err.message;
  }

  function turnstileInto(el, sitekey) {
    if (!sitekey || !el) return;
    el.innerHTML = `<div class="cf-turnstile" data-sitekey="${esc(sitekey)}" data-theme="dark"></div>`;
    if (!document.querySelector("script[data-turnstile]")) {
      const sc = document.createElement("script");
      sc.src = "https://challenges.cloudflare.com/turnstile/v0/api.js";
      sc.async = true;
      sc.dataset.turnstile = "1";
      document.head.appendChild(sc);
    } else if (window.turnstile) {
      window.turnstile.render(el.firstChild);
    }
  }

  // --- /skins/submit/ ---

  async function submitPage() {
    const who = await me;
    const f = $("#share");
    if (!who.user) {
      f.outerHTML = `<p><a class="btn btn-primary" href="${signIn()}">Sign in with GitHub</a> to share a skin. Only your GitHub name and picture are kept.</p>`;
      return;
    }
    turnstileInto(f.querySelector(".ts"), who.turnstile);
    const form = () => {
      const data = new FormData(f);
      data.set("tags", [...f.querySelectorAll("[name=tag]:checked")].map((c) => c.value).join(","));
      data.delete("tag");
      return data;
    };
    const show = (report, problems) => {
      const lines = [];
      if (report?.ok) {
        lines.push(`<li class="ok">✓ ${esc(report.name)} ${esc(report.version)} · ${report.schemes.length} scheme${report.schemes.length === 1 ? "" : "s"} · ${esc(report.license)}</li>`);
        lines.push(`<li class="ok">✓ ${esc(layers(report.assets))}</li>`);
        for (const sc of report.schemes) lines.push(`<li>${preview(sc).replace('class="pv"', 'class="pv" style="width:180px;display:inline-grid"')} ${esc(sc.name)}</li>`);
      }
      for (const p of problems || []) lines.push(`<li class="err">✗ ${esc(p)}</li>`);
      for (const e of report?.errors || []) if (!(problems || []).includes(e)) lines.push(`<li class="err">✗ ${esc(e)}</li>`);
      for (const w of report?.warnings || []) lines.push(`<li class="warn">! ${esc(w)}</li>`);
      $("#report").innerHTML = `<ul class="sk-report">${lines.join("")}</ul>`;
      const pic = (report?.chips || []).some((c) => c === "Background" || c === "Logo");
      $("#rights").hidden = !pic;
      f.rights.required = pic;
    };
    f.file.onchange = async () => {
      const data = form();
      data.set("action", "check");
      $("#report").textContent = "Checking…";
      try {
        const r = await api("/api/skins", { method: "POST", body: data });
        show(r.report, r.problems);
      } catch (e) {
        $("#report").innerHTML = `<p class="err">${esc(e.message)}</p>`;
      }
    };
    f.onsubmit = async (e) => {
      e.preventDefault();
      const data = form();
      data.set("action", "publish");
      try {
        const r = await api("/api/skins", { method: "POST", body: data });
        location.href = `/skins/${r.slug}/`;
      } catch (err) {
        if (err.data?.report) show(err.data.report, [err.message]);
        else $("#report").innerHTML = `<p class="err">${esc(err.message)}</p>`;
      }
    };
  }

  if (page === "skins") listPage();
  if (page === "skin") skinPage();
  if (page === "skin-submit") submitPage();
})();
