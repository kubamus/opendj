// The Gear page: loads gear.json (tools/gear.py) and the community mapping
// counts (/api/mappings/summary) and draws the grid or list.
(() => {
  const $ = (s) => document.querySelector(s);
  const esc = (s) => String(s).replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);
  const LABEL = { supported: "Supported", beta: "Beta", planned: "Coming soon", community: "Community" };
  // The twelve categories (tools/gear.py CATEGORIES), in menu order.
  const CAT = { decks: "Decks", mixers: "Mixers", standalone: "Standalone", keys: "Keys", pads: "Pads",
    assignable: "Assignable", surfaces: "Surfaces", sequencers: "Sequencers", grooveboxes: "Grooveboxes",
    synths: "Synths", pedals: "Pedals", wind: "Wind" };
  const norm = (s) => s.toLowerCase().replace(/[^a-z0-9]/g, "");
  const rank = (c) => (c.pic ? 2 : 0) + (c.status === "supported" ? 1 : 0);
  let D = [];
  let S = {};
  let filter = "all";
  let view = "grid";
  try { view = localStorage.getItem("gearView") || "grid"; } catch (e) { /* private mode */ }

  const tags = (c) => {
    let t = `<span class="gtag ${c.status}">${LABEL[c.status]}</span>`;
    t += `<span class="gtag cat">${CAT[c.type]}</span>`;
    if (c.guide) t += '<span class="gtag guide">Guide</span>';
    if (c.hid) t += '<span class="gtag hid">HID</span>';
    const s = S[c.slug];
    if (s) t += `<span class="gtag maps">${s.count} community${s.best ? ` · ★ ${s.best}` : ""}</span>`;
    return t;
  };
  const pic = (c) => c.pic
    ? `<div class="gpic"><img src="${esc(c.pic)}" alt="" loading="lazy" decoding="async"></div>`
    : `<div class="gpic none"><div><b>${esc(c.name)}</b><small>${c.status === "planned" ? "Mapping on the way" : "Mapping included"}</small></div></div>`;
  const open = (c, cls) => `<a class="${cls}" href="/gear/${esc(c.slug)}/">`;
  const close = () => "</a>";
  const card = (c) => `${open(c, "gcard")}${pic(c)}<div class="gmeta"><span class="v">${esc(c.brand)}</span><span class="n">${esc(c.name)}</span><div class="gtags">${tags(c)}</div>${c.status === "beta" ? '<span class="help-test">Own one? Help test it →</span>' : ""}</div>${close(c)}`;
  const row = (c) => `${open(c, "grow")}${pic(c)}<span><span class="n">${esc(c.name)}</span><br><span class="v">${esc(c.brand)}</span></span><span class="v col">${CAT[c.type]} · ${c.hid ? "USB HID" : "MIDI"}</span><div class="gtags">${tags(c)}</div>${close(c)}`;

  function render() {
    const q = norm($("#q").value);
    const b = $("#brand").value;
    const ty = $("#type").value;
    const az = $("#sort").value === "az";
    const hits = D.filter((c) => (!b || c.brand === b) && (!ty || c.type === ty)
      && (!q || norm(c.brand + c.name).includes(q) || norm(c.name).includes(q))
      && (filter === "all" || c.status === filter || (filter === "maps" && S[c.slug])));
    hits.sort((x, y) => (az ? 0 : rank(y) - rank(x)) || x.name.localeCompare(y.name, undefined, { numeric: true }));
    $("#count").textContent = hits.length === D.length ? `Showing all ${D.length}` : `${hits.length} of ${D.length}`;
    $("#clear").hidden = !(q || b || ty || filter !== "all");
    const one = view === "grid" ? card : row;
    const box = view === "grid" ? "ggrid" : "glist";
    let h = "";
    if (!hits.length) {
      h = `<div class="empty">Nothing matches “${esc($("#q").value)}”. <a href="https://github.com/openwave-studio/opendj/issues/new?template=controller.yml">Request it</a> or map it yourself in the Controller Editor.</div>`;
    } else if (q || b || az) {
      h = `<div class="${box} flat">${hits.map(one).join("")}</div>`;
    } else {
      const groups = {};
      hits.forEach((c) => (groups[c.brand] = groups[c.brand] || []).push(c));
      const weight = (k) => groups[k].reduce((s, c) => s + rank(c), 0);
      Object.keys(groups).sort((x, y) => weight(y) - weight(x) || groups[y].length - groups[x].length)
        .forEach((k) => { h += `<h2>${esc(k)} <span>${groups[k].length}</span></h2><div class="${box}">${groups[k].map(one).join("")}</div>`; });
    }
    $("#out").innerHTML = h;
  }

  const setFilter = (f) => {
    filter = f;
    document.querySelectorAll(".chip").forEach((x) => x.setAttribute("aria-pressed", x.dataset.f === f));
    render();
  };
  const setView = (v) => {
    view = v;
    $("#vGrid").setAttribute("aria-pressed", v === "grid");
    $("#vList").setAttribute("aria-pressed", v === "list");
    try { localStorage.setItem("gearView", v); } catch (e) { /* private mode */ }
    render();
  };

  function start([data, summary]) {
    S = summary;
    D = data;
    // A community mapping for gear the list doesn't have yet adds it.
    Object.entries(S).forEach(([slug, s]) => {
      if (D.some((c) => c.slug === slug)) return;
      const [brand, ...model] = s.name.split(" ");
      D.push({ slug, name: model.join(" ") || brand, brand, status: "community", type: "assignable", pic: "" });
    });
    const brands = {};
    D.forEach((c) => (brands[c.brand] = (brands[c.brand] || 0) + 1));
    const names = Object.keys(brands).sort((a, b) => a.localeCompare(b));
    $("#brand").innerHTML = `<option value="">All brands (${D.length})</option>`
      + names.map((b) => `<option value="${esc(b)}">${esc(b)} (${brands[b]})</option>`).join("");
    const cats = {};
    D.forEach((c) => (cats[c.type] = (cats[c.type] || 0) + 1));
    $("#type").innerHTML = '<option value="">All categories</option>'
      + Object.keys(CAT).filter((k) => cats[k]).map((k) => `<option value="${k}">${CAT[k]} (${cats[k]})</option>`).join("");
    $("#sTotal").textContent = D.length;
    $("#sBrands").textContent = names.length;
    $("#sSupported").textContent = D.filter((c) => c.status === "supported").length;
    $("#nBeta").textContent = D.filter((c) => c.status === "beta").length;
    const feat = D.filter((c) => c.featured);
    if (feat.length) {
      $("#featured").innerHTML = feat.map((c) => `<a class="fcard" href="${esc(c.page)}"><div>${c.pic ? `<img src="${esc(c.pic)}" alt="${esc(c.brand + " " + c.name)}">` : ""}</div><div><span class="gtag ${c.status}">${LABEL[c.status]}</span><h2>${esc(c.name)}</h2><p>${esc(c.featured)}</p><span class="ggo">Read the guide →</span></div></a>`).join("");
      $("#featured").hidden = false;
    }
    setView(view);
  }

  document.querySelectorAll(".chip").forEach((btn) => (btn.onclick = () => setFilter(btn.dataset.f)));
  $("#vGrid").onclick = () => setView("grid");
  $("#vList").onclick = () => setView("list");
  $("#q").oninput = render;
  $("#brand").onchange = render;
  $("#type").onchange = render;
  $("#sort").onchange = render;
  $("#clear").onclick = () => { $("#q").value = ""; $("#brand").value = ""; $("#type").value = ""; setFilter("all"); };
  $("#showBeta").onclick = () => { setFilter("beta"); $(".bar").scrollIntoView({ behavior: "smooth" }); };
  document.addEventListener("keydown", (e) => {
    if (e.key === "/" && document.activeElement !== $("#q")) { e.preventDefault(); $("#q").focus(); }
  });

  const summary = fetch("/api/mappings/summary").then((r) => (r.ok ? r.json() : {}))
    .then((j) => j.controllers || {}).catch(() => ({}));
  Promise.all([fetch("/gear/gear.json").then((r) => r.json()), summary]).then(start)
    .catch(() => { $("#count").textContent = "The list didn't load. Refresh to try again."; });
})();
