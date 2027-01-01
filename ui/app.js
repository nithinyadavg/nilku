"use strict";
// The sidebar and command bar. Rust owns the state and sends all of it to
// nilku.update(); this file draws it and sends commands back.
// The web page is a separate native view placed exactly over each .pane.

const $ = (id) => document.getElementById(id);
const send = (cmd, rest) => window.ipc.postMessage(JSON.stringify({ cmd, ...rest }));
const ICON = {
  pin: "M5.5 2.5h5M6.5 2.5v4L4 9.5h8L9.5 6.5v-4M8 9.5v4",
  split: "M3 3h10v10H3zM8 3v10",
  close: "m4 4 8 8M12 4l-8 8",
  mini: "M2.5 3.5h11v9h-11zM8.5 8.5h5v4h-5z",
  fold: "m4 6 4 4 4-4",
};
let S = null;         // latest state
let bar = null;       // null, "new", "here" or "split"
let picks = [], at = 0;
let lastLayout = "";

function el(tag, props = {}, ...kids) {
  const e = Object.assign(document.createElement(tag), props);
  e.append(...kids);
  return e;
}
function icon(d) {
  const ns = "http://www.w3.org/2000/svg";
  const s = document.createElementNS(ns, "svg"), p = document.createElementNS(ns, "path");
  s.setAttribute("viewBox", "0 0 16 16"); p.setAttribute("d", d); s.append(p);
  return s;
}
function host(url) {
  if (url.startsWith("nilku:")) return "Nilku";
  try { return new URL(url).hostname.replace(/^www\./, ""); } catch { return url; }
}
const label = (t) => t.title || host(t.url);

// Sites get a letter tile, because fetching icons would mean extra requests.
function mark(url, name) {
  const h = host(url);
  const text = name ? name.replace(/[^\p{L}\p{N} ]/gu, "").split(" ").filter(Boolean).slice(0, 2).map((w) => w[0]).join("") : h[0];
  const m = el("span", { className: "mark", textContent: text || "?" });
  let n = 0;
  for (const ch of h) n = (n * 31 + ch.charCodeAt(0)) % 360;
  m.style.setProperty("--t", n);
  return m;
}

// A list of tabs. Neighbours from the same stack sit under one heading.
const folded = new Set();
function rows(tabs, pinned) {
  const out = [];
  for (let i = 0; i < tabs.length;) {
    const name = tabs[i].stack;
    let j = i + 1;
    while (name && j < tabs.length && tabs[j].stack === name) j++;
    const group = tabs.slice(i, j);
    i = j;
    if (!name) { out.push(row(group[0])); continue; }
    const key = `${S.space} ${pinned} ${name}`, shut = folded.has(key);
    const head = el("button", { className: "stackname", ariaExpanded: String(!shut) }, icon(ICON.fold), el("span", { textContent: name }), el("i", { textContent: group.length }));
    head.onclick = () => { shut ? folded.delete(key) : folded.add(key); draw(); };
    const tool = (ic, title, cmd) => {
      const b = el("button", { title, ariaLabel: title }, icon(ICON[ic]));
      b.onclick = () => send(cmd, { name, pinned });
      return b;
    };
    const acts = el("span", { className: "acts" }, tool("pin", pinned ? "Unpin all" : "Pin all", "keepstack"), tool("close", pinned ? "Put all to sleep" : "Close all", "closestack"));
    // A folded stack still shows the tab you are looking at.
    const inside = group.filter((t) => !shut || S.panes.includes(t.id)).map(row);
    out.push(el("li", { className: "stack" + (shut ? " shut" : "") }, el("div", { className: "stackhead" }, head, acts), el("ul", {}, ...inside)));
  }
  return out;
}

function row(t) {
  const shown = S.panes.includes(t.id);
  const act = (name, title, fn) => {
    const b = el("button", { title, ariaLabel: title }, icon(ICON[name]));
    b.onclick = fn;
    return b;
  };
  const acts = el("span", { className: "acts" });
  if (!shown && S.panes.length && S.panes.length < S.maxPanes) acts.append(act("split", "Open beside the current page", () => send("splitwith", { id: t.id })));
  acts.append(act("pin", t.pinned ? "Unpin" : "Pin", () => send("pin", { id: t.id })));
  if (!t.pinned || !t.asleep) acts.append(act("close", t.pinned ? "Put to sleep" : "Close", () => send("close", { id: t.id })));
  const hit = el("button", { title: label(t), ariaLabel: label(t) });
  hit.onclick = () => send("select", { id: t.id });
  const li = el("li", { className: "tab" }, hit, mark(t.url), el("span", { className: "name", textContent: label(t) }), acts);
  li.onauxclick = (e) => { if (e.button === 1) send("close", { id: t.id }); };
  li.classList.toggle("shown", shown);
  li.classList.toggle("split", shown && S.panes.length > 1);
  li.classList.toggle("now", S.panes[S.focus] === t.id);
  li.classList.toggle("asleep", t.asleep);
  li.classList.toggle("loading", t.loading);
  return li;
}

function draw() {
  const space = S.spaces.find((s) => s.id === S.space);
  const now = S.tabs.find((t) => t.id === S.panes[S.focus]);
  paint(space.look, S.chrome);
  document.body.classList.toggle("mac", S.os === "macos");
  $("spacename").textContent = space.name;
  $("address").textContent = now && !now.url.startsWith("nilku:") ? host(now.url) : "Search or enter address";
  $("address").classList.toggle("insecure", !!now && now.url.startsWith("http:") && !/^(localhost|127\.)/.test(host(now.url)));
  const open = S.tabs.filter((t) => !t.pinned);
  $("pinned").replaceChildren(...rows(S.tabs.filter((t) => t.pinned), true));
  $("open").replaceChildren(...rows(open, false));
  $("clear").hidden = !open.some((t) => !S.panes.includes(t.id));
  $("spaces").replaceChildren(...S.spaces.map((s) => {
    const b = el("button", { title: s.name, ariaLabel: s.name, className: s.id === S.space ? "on" : "" }, el("i"));
    paintSwatch(b, s.look);
    b.onclick = () => send("space", { id: s.id });
    return b;
  }));
  drawStage(false);
  if (!$("settings").hidden) drawSettings(space);
  layout();
}

// Rebuilt only when its shape changes, so typing in a note is never interrupted.
let stageShape = "";
function drawStage(force) {
  const tabs = S.panes.map((id) => S.tabs.find((t) => t.id === id)).filter(Boolean);
  const inner = (t) => t.url.startsWith("nilku:");
  const shape = JSON.stringify(tabs.length ? [S.space, tabs.map((t) => [t.id, inner(t)])]
    : [S.space, S.shortcuts, S.spaces.find((s) => s.id === S.space).name]);
  const stage = $("stage");
  if (force || shape !== stageShape) {
    stageShape = shape;
    notesEl = null;
    stage.dataset.count = tabs.length;
    stage.replaceChildren(...(tabs.length ? tabs.map(pane) : [homePage()]));
    const at = tabs[S.focus];
    if (notesEl && !bar && at && inner(at)) focusNotes();
  } else drawNotes();
  [...stage.querySelectorAll(".pane")].forEach((p, i) => {
    p.classList.toggle("now", tabs.length > 1 && i === S.focus);
    p.querySelector(".title").textContent = label(tabs[i]);
  });
}

function pane(t) {
  const inner = t.url.startsWith("nilku:");
  const act = (name, title, fn) => {
    const b = el("button", { title, ariaLabel: title }, icon(ICON[name]));
    b.onclick = (e) => { e.stopPropagation(); fn(); };
    return b;
  };
  const title = el("button", { className: "title" });
  title.onclick = () => { send("select", { id: t.id }); if (!inner) send("key", { key: "address" }); };
  const top = el("div", { className: "top" }, title);
  if (!inner) top.append(act("mini", "Move to mini player", () => { send("select", { id: t.id }); send("key", { key: "mini" }); }));
  top.append(act("split", "Open another page beside this", () => openBar("split")),
    act("close", "Close", () => send("close", { id: t.id })));
  top.onmousedown = (e) => { if (e.target === top) dragWindow(e); };
  const body = el("div", { className: inner ? "inner" : "page" }, ...(inner ? [notesPage()] : []));
  const p = el("section", { className: "pane" }, top, body);
  if (inner) p.addEventListener("pointerdown", () => { if (S.panes[S.focus] !== t.id) send("select", { id: t.id }); });
  return p;
}

function layout() {
  const areas = [...document.querySelectorAll(".pane")].map((pane) => {
    const p = pane.querySelector(".page, .inner");
    const r = p.getBoundingClientRect();
    return { x: r.x, y: r.y, w: r.width, h: r.height };
  });
  const text = JSON.stringify(areas);
  if (text !== lastLayout) { lastLayout = text; send("layout", { areas }); }
}

// ---- command bar ----------------------------------------------------------

function openBar(mode) {
  if (mode === "split" && !S.panes.length) mode = "new";
  bar = mode;
  const now = S.tabs.find((t) => t.id === S.panes[S.focus]);
  $("bar").hidden = false;
  $("query").value = mode === "here" && now ? now.url : "";
  $("query").placeholder = mode === "split" ? "Open beside this page" : "Search or enter an address";
  $("query").focus();
  $("query").select();
  suggest(mode === "here");
}
function closeBar(focusPage) {
  if (!bar) return;
  bar = null;
  $("bar").hidden = true;
  layout();
  if (focusPage) send("focuspage");
}

// Suggestions come only from open tabs and the list below. Nothing typed here
// leaves the computer until Enter is pressed.
const ACTIONS = [
  ["Split view", () => openBar("split"), () => S.panes.length && S.panes.length < S.maxPanes],
  ["Notes", () => send("key", { key: "notes" }), () => true],
  ["Home page of this space", () => send("key", { key: "home" }), () => S.panes.length],
  ["Move to mini player", () => send("key", { key: "mini" }), () => S.panes.length || S.mini !== null],
  ["Keep this site out of stacks", () => send("stack", { id: S.panes[S.focus], name: "" }), () => S.panes.length],
  ["Change colours and look", () => settings(true, "look"), () => true],
  ["Close split view", () => send("unsplit"), () => S.panes.length > 1],
  ["Pin or unpin this tab", () => send("pin", { id: S.panes[S.focus] }), () => S.panes.length],
  ["Reopen closed tab", () => send("key", { key: "reopen" }), () => true],
  ["Show or hide sidebar", () => toggleSide(), () => true],
  ["Settings", () => settings(true), () => true],
  ["Sign out of all sites in this space", () => send("forget"), () => true],
];
function suggest(untouched) {
  const q = $("query").value.trim(), low = q.toLowerCase();
  const hit = (s) => s.toLowerCase().includes(low);
  picks = [];
  const named = /^stack\s+(.+)/i.exec(q), here = S.tabs.find((t) => t.id === S.panes[S.focus]);
  if (named && here && !here.url.startsWith("nilku:")) {
    picks.push({ text: `Put ${host(here.url)} in the ${named[1]} stack`, hint: "Action", run: () => send("stack", { id: here.id, name: named[1] }) });
  }
  if (q && !untouched) picks.push({ text: q, hint: bar === "split" ? "Open beside" : "Go", run: () => send("open", { text: q, place: bar }) });
  const tabs = S.tabs.filter((t) => !S.panes.includes(t.id) && (!low || hit(t.title) || hit(t.url)));
  if (!untouched) for (const t of tabs.slice(0, 5)) {
    const split = bar === "split";
    picks.push({ text: label(t), url: t.url, hint: split ? "Open beside" : "Switch to tab", run: () => send(split ? "splitwith" : "select", { id: t.id }) });
  }
  if (low && !untouched && bar !== "split") for (const [name, run, ok] of ACTIONS) {
    if (low.length > 1 && ok() && hit(name)) picks.push({ text: name, hint: "Action", run });
  }
  at = 0;
  drawPicks();
  layout();
}
function drawPicks() {
  $("results").replaceChildren(...picks.map((p, i) => {
    const li = el("li", { className: i === at ? "on" : "" },
      ...(p.url ? [mark(p.url)] : []),
      el("span", { className: "name", textContent: p.text }), el("span", { className: "hint", textContent: p.hint }));
    li.onmousedown = (e) => { e.preventDefault(); at = i; choose(); };
    return li;
  }));
}
function choose() {
  const q = $("query").value.trim();
  const run = picks[at] ? picks[at].run : q ? () => send("open", { text: q, place: "here" }) : null;
  const mode = bar;
  if (run) run();
  if (bar === mode) closeBar(true);
}
$("query").oninput = () => suggest(false);
$("query").onkeydown = (e) => {
  if (e.isComposing) return;
  const step = { ArrowDown: 1, ArrowUp: -1 }[e.key];
  if (step && picks.length) { at = (at + step + picks.length) % picks.length; drawPicks(); }
  else if (e.key === "Enter") choose();
  else if (e.key === "Escape") closeBar(true);
  else return;
  e.preventDefault();
};

// ---- sidebar --------------------------------------------------------------

function toggleSide() {
  document.body.classList.remove("peek");
  document.body.classList.toggle("away");
  layout();
}
// With the sidebar hidden, touching the window's left edge brings it back for a moment.
const peek = (on) => () => {
  if (!document.body.classList.contains("away")) return;
  document.body.classList.toggle("peek", on);
  layout();
};
$("edge").onmouseenter = peek(true);
$("side").onmouseleave = (e) => { if (e.relatedTarget !== $("edge")) peek(false)(); };

let settingsPage = "space";
function settings(show, page) {
  if (page) settingsPage = page;
  $("settings").hidden = !show;
  $("browse").hidden = show;
  if (show) { document.body.classList.remove("away"); drawSettings(S.spaces.find((s) => s.id === S.space)); layout(); }
}
function drawSettings(space) {
  for (const b of $("s-tabs").children) b.ariaSelected = String(b.dataset.page === settingsPage);
  for (const d of $("s-body").children) d.hidden = d.dataset.of !== settingsPage;
  if (document.activeElement !== $("s-name")) $("s-name").value = space.name;
  const others = S.spaces.filter((s) => s.id !== space.id);
  const shared = others.find((s) => s.profile === space.profile);
  $("s-profile").replaceChildren(el("option", { value: 0, textContent: "Only for this space" }),
    ...others.map((s) => el("option", { value: s.id, textContent: "Shared with " + s.name })));
  $("s-profile").value = shared ? shared.id : 0;
  $("s-keep").checked = S.keepLogins;
  $("s-remove").hidden = S.spaces.length < 2;
  $("s-engine").replaceChildren(...S.engines.map((e) => el("option", { value: e, textContent: e })));
  $("s-engine").value = S.engine;
  $("s-sleep").value = S.sleep;
  $("s-stack").checked = S.autoStack;
  $("s-shorts").checked = S.shortsInMini;
  $("s-remember").checked = S.remember;
  drawLook(space);
}
for (const b of $("s-tabs").children) b.onclick = () => settings(true, b.dataset.page);
$("s-profile").onchange = (e) => send("profile", { id: +e.target.value });
for (const [id, cmd] of [["s-keep", "keeplogins"], ["s-stack", "autostack"], ["s-shorts", "shortsinmini"]]) {
  $(id).onchange = (e) => send(cmd, { value: e.target.checked });
}
$("s-name").onchange = (e) => send("editspace", { name: e.target.value });
$("s-engine").onchange = (e) => send("engine", { value: e.target.value });
$("s-sleep").onchange = (e) => send("sleep", { value: +e.target.value });
$("s-remember").onchange = (e) => send("remember", { value: e.target.checked });
$("s-forget").onclick = () => send("forget");
let armed;
$("s-remove").onclick = (e) => {
  // Two clicks, because this closes every tab in the space.
  const b = e.target, reset = () => { armed = 0; b.textContent = "Delete space"; };
  if (armed) { clearTimeout(armed); reset(); send("removespace"); return; }
  b.textContent = "Click again to delete";
  armed = setTimeout(reset, 3000);
};
$("s-done").onclick = () => settings(false);
$("gear").onclick = () => settings($("settings").hidden);
$("addspace").onclick = () => {
  const names = Object.keys(PRESETS);
  send("addspace", { look: { preset: names[S.spaces.length % names.length] } });
  settings(true, "space");
};
$("spacename").onclick = () => send("key", { key: "home" });

// Swipe sideways on the sidebar to change space.
let swipe = 0, swipeRest = 0;
$("side").addEventListener("wheel", (e) => {
  if (Math.abs(e.deltaX) <= Math.abs(e.deltaY)) return;
  e.preventDefault();
  if (e.timeStamp < swipeRest) { swipeRest = Math.max(swipeRest, e.timeStamp + 120); return; }
  swipe += e.deltaX;
  if (Math.abs(swipe) < 60) return;
  send("key", { key: swipe > 0 ? "spacenext" : "spaceprev" });
  swipe = 0;
  swipeRest = e.timeStamp + 350; // one swipe, one space
}, { passive: false });
$("new").onclick = () => openBar("new");
$("address").onclick = () => send("key", { key: "address" });
$("clear").onclick = () => send("clear");
for (const b of document.querySelectorAll("[data-key]")) b.onclick = () => send("key", { key: b.dataset.key });

function dragWindow(e) {
  if (e.button || e.target.closest("button") || S.os !== "macos") return;
  send(e.detail === 2 ? "zoomwindow" : "drag");
}
document.querySelector(".drag").onmousedown = dragWindow;
addEventListener("contextmenu", (e) => { if (!/^(INPUT|TEXTAREA)$/.test(e.target.tagName)) e.preventDefault(); });

// Shortcuts while the sidebar, not a page, has the keyboard. macOS uses its menu bar.
addEventListener("keydown", (e) => {
  if (!S || S.os === "macos") return;
  const k = e.key.toLowerCase();
  let key;
  if (e.ctrlKey && !e.altKey) {
    key = (e.shiftKey ? { t: "reopen", d: "split", m: "mini", h: "home", n: "notes", tab: "prev" }
      : { t: "newtab", l: "address", w: "close", r: "reload", s: "sidebar", tab: "next", "=": "zoomin", "-": "zoomout", "0": "zoomreset", "[": "back", "]": "forward" })[k]
      || (/^[1-9]$/.test(k) ? "tab" + k : null);
  } else if (e.ctrlKey && e.altKey) key = { arrowright: "spacenext", arrowleft: "spaceprev" }[k];
  else if (e.altKey && /^[1-9]$/.test(k)) key = "space" + k;
  if (key) { e.preventDefault(); send("key", { key }); }
});
new ResizeObserver(layout).observe($("stage"));

let toastTimer;
window.nilku = {
  update(state) { S = state; draw(); },
  key(k) {
    if (k === "sidebar") toggleSide();
    else openBar({ newtab: "new", address: "here", split: "split" }[k]);
  },
  toast(text) {
    $("toast").textContent = text;
    clearTimeout(toastTimer);
    toastTimer = setTimeout(() => ($("toast").textContent = ""), 4000);
  },
};
setupLook();
send("ready");
