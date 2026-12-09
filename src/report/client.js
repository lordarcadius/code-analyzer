
(function () {
  var tip = document.getElementById("tip");
  function place(x, y) {
    var w = tip.offsetWidth, h = tip.offsetHeight;
    var left = Math.min(x + 12, window.innerWidth - w - 8);
    var top = y - h - 12 < 8 ? y + 16 : y - h - 12;
    tip.style.left = left + "px";
    tip.style.top = top + "px";
  }
  document.addEventListener("mouseover", function (e) {
    var el = e.target.closest && e.target.closest("[data-tip]");
    if (!el) { tip.hidden = true; return; }
    tip.textContent = el.getAttribute("data-tip");
    tip.hidden = false;
    place(e.clientX, e.clientY);
  });
  document.addEventListener("mousemove", function (e) { if (!tip.hidden) place(e.clientX, e.clientY); });
  document.addEventListener("focusin", function (e) {
    var el = e.target.closest && e.target.closest("[data-tip]");
    if (!el) { tip.hidden = true; return; }
    var r = el.getBoundingClientRect();
    tip.textContent = el.getAttribute("data-tip");
    tip.hidden = false;
    place(r.left + r.width / 2, r.top);
  });
  document.addEventListener("focusout", function () { tip.hidden = true; });

  document.querySelectorAll("table.sortable").forEach(function (table) {
    var heads = table.tHead.rows[0].cells;
    Array.prototype.forEach.call(heads, function (th, col) {
      var btn = th.querySelector("button");
      if (!btn) return;
      btn.addEventListener("click", function () {
        var dir = th.getAttribute("aria-sort") === "descending" ? "ascending" : "descending";
        Array.prototype.forEach.call(heads, function (h) { h.removeAttribute("aria-sort"); });
        th.setAttribute("aria-sort", dir);
        var numeric = th.classList.contains("num");
        var body = table.tBodies[0];
        var rows = Array.prototype.slice.call(body.rows);
        rows.sort(function (a, b) {
          var x = a.cells[col], y = b.cells[col];
          var r = numeric
            ? parseFloat(x.getAttribute("data-v")) - parseFloat(y.getAttribute("data-v"))
            : x.textContent.localeCompare(y.textContent);
          return dir === "ascending" ? r : -r;
        });
        rows.forEach(function (r) { body.appendChild(r); });
      });
    });
  });

  // Each select filters rows on the row attribute named by its data-attr.
  document.querySelectorAll("[data-filter-for]").forEach(function (box) {
    var table = document.getElementById(box.getAttribute("data-filter-for"));
    var text = box.querySelector("input");
    var selects = box.querySelectorAll("select");
    function apply() {
      var q = text ? text.value.trim().toLowerCase() : "";
      Array.prototype.forEach.call(table.tBodies[0].rows, function (row) {
        var ok = !q || row.textContent.toLowerCase().indexOf(q) >= 0;
        Array.prototype.forEach.call(selects, function (s) {
          if (s.value && row.getAttribute(s.getAttribute("data-attr")) !== s.value) ok = false;
        });
        row.hidden = !ok;
      });
    }
    if (text) text.addEventListener("input", apply);
    Array.prototype.forEach.call(selects, function (s) { s.addEventListener("change", apply); });
  });

  var tree = document.getElementById("dir-tree");
  if (tree) {
    var refresh = function () {
      var hiddenBelow = Infinity;
      Array.prototype.forEach.call(tree.tBodies[0].rows, function (row) {
        var depth = Number(row.getAttribute("data-depth"));
        if (depth > hiddenBelow) { row.hidden = true; return; }
        hiddenBelow = Infinity;
        row.hidden = false;
        var btn = row.querySelector("button.toggle");
        if (btn && btn.getAttribute("aria-expanded") === "false") hiddenBelow = depth;
      });
    };
    tree.addEventListener("click", function (e) {
      var btn = e.target.closest("button.toggle");
      if (!btn) return;
      btn.setAttribute("aria-expanded", btn.getAttribute("aria-expanded") === "true" ? "false" : "true");
      refresh();
    });
  }

  var side = document.getElementById("side");
  var menu = document.getElementById("menu");
  var backdrop = document.getElementById("backdrop");
  var canvas = document.querySelector(".canvas");
  function setOpen(open, refocus) {
    document.body.classList.toggle("nav-open", open);
    menu.setAttribute("aria-expanded", String(open));
    backdrop.hidden = !open;
    canvas.inert = open;
    if (open) side.querySelector("a").focus();
    else if (refocus) menu.focus();
  }
  menu.addEventListener("click", function () { setOpen(true); });
  document.getElementById("menu-close").addEventListener("click", function () { setOpen(false, true); });
  backdrop.addEventListener("click", function () { setOpen(false, true); });
  side.addEventListener("click", function (e) { if (e.target.closest("a")) setOpen(false, false); });
  document.addEventListener("keydown", function (e) {
    if (e.key === "Escape" && document.body.classList.contains("nav-open")) setOpen(false, true);
  });

  // One section shows at a time; the URL hash names it, so links, reload and back/forward open it.
  var where = document.getElementById("where");
  var screens = document.querySelectorAll("main > section[id]");
  var current = null;
  function show(moveFocus) {
    var id = location.hash.slice(1);
    var next = screens[0];
    Array.prototype.forEach.call(screens, function (s) { if (s.id === id) next = s; });
    Array.prototype.forEach.call(screens, function (s) { s.classList.toggle("shown", s === next); });
    if (current) current.removeAttribute("aria-current");
    current = side.querySelector('a[href="#' + next.id + '"]');
    current.setAttribute("aria-current", "page");
    where.textContent = current.textContent;
    window.scrollTo(0, 0);
    if (moveFocus) {
      var heading = next.querySelector("h2");
      heading.setAttribute("tabindex", "-1");
      heading.focus({ preventScroll: true });
    }
  }
  if ("scrollRestoration" in history) history.scrollRestoration = "manual";
  document.body.classList.add("screens");
  show(false);
  window.addEventListener("hashchange", function () { show(true); });

  var opened = [];
  window.addEventListener("beforeprint", function () {
    document.querySelectorAll("details:not([open])").forEach(function (d) { d.open = true; opened.push(d); });
  });
  window.addEventListener("afterprint", function () {
    opened.forEach(function (d) { d.open = false; });
    opened = [];
  });
})();
