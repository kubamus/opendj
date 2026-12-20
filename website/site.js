// Filters on the Questions (/faq/) and open-source apps (/apps/) pages.
// Without JS every question and app is simply listed.
(function () {
  function norm(s) { return s.toLowerCase().normalize("NFD").replace(/[̀-ͯ]/g, ""); }

  // Questions: typing hides the questions that don't match and opens those that do.
  var q = document.querySelector("[data-faq-search]");
  if (q) {
    var items = Array.prototype.slice.call(document.querySelectorAll(".faq-group details"));
    var count = document.querySelector("[data-faq-count]");
    var total = items.length;
    q.addEventListener("input", function () {
      var words = norm(q.value).split(/\s+/).filter(Boolean);
      var shown = 0;
      items.forEach(function (d) {
        var text = norm(d.textContent);
        var hit = words.every(function (w) { return text.indexOf(w) !== -1; });
        d.hidden = !hit;
        d.open = words.length > 0 && hit;
        if (hit) shown++;
      });
      document.querySelectorAll(".faq-group").forEach(function (g) {
        g.hidden = !g.querySelector("details:not([hidden])");
      });
      count.textContent = words.length ? shown + " of " + total + " questions" : total + " questions";
    });
  }

  // Apps: a category chip and the search box together.
  var list = document.querySelector("[data-apps]");
  if (list) {
    var cards = Array.prototype.slice.call(list.querySelectorAll(".app-card"));
    var search = document.querySelector("[data-app-search]");
    var chips = Array.prototype.slice.call(document.querySelectorAll(".app-chip[data-cat]"));
    var counter = document.querySelector("[data-app-count]");
    var cat = "";
    function apply() {
      var words = norm(search.value).split(/\s+/).filter(Boolean);
      var shown = 0;
      cards.forEach(function (c) {
        var text = norm(c.textContent);
        var hit = (!cat || c.dataset.cat === cat) && words.every(function (w) { return text.indexOf(w) !== -1; });
        c.hidden = !hit;
        if (hit) shown++;
      });
      counter.textContent = shown + (shown === 1 ? " app" : " apps");
    }
    chips.forEach(function (chip) {
      chip.addEventListener("click", function () {
        cat = chip.dataset.cat;
        chips.forEach(function (c) { c.setAttribute("aria-pressed", String(c === chip)); });
        apply();
      });
    });
    search.addEventListener("input", apply);
  }
})();

// Apps: star counts the build couldn't get from GitHub come from /api/stars.
(function () {
  var cards = Array.prototype.slice.call(document.querySelectorAll(".app-card[data-repo]")).filter(function (c) { return !c.querySelector(".stars"); });
  if (!cards.length) return;
  function short(n) { return n >= 1000 ? (n / 1000).toFixed(1).replace(/\.0$/, "") + "k" : String(n); }
  fetch("/api/stars")
    .then(function (r) { return r.ok ? r.json() : Promise.reject(r.status); })
    .then(function (counts) {
      cards.forEach(function (c) {
        var n = counts[c.dataset.repo];
        if (typeof n !== "number") return;
        var s = document.createElement("span");
        s.className = "stars";
        s.title = n.toLocaleString("en-US") + " stars on GitHub";
        s.innerHTML = '<svg width="13" height="13" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path d="M12 2.5l2.9 6.1 6.6.8-4.9 4.6 1.3 6.6L12 17.3l-5.9 3.3 1.3-6.6-4.9-4.6 6.6-.8z"/></svg>';
        s.appendChild(document.createTextNode(short(n)));
        var hidden = document.createElement("span");
        hidden.className = "visually-hidden";
        hidden.textContent = " GitHub stars";
        s.appendChild(hidden);
        c.querySelector(".foot").prepend(s);
      });
    })
    .catch(function () {});
})();
