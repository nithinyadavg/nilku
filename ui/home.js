"use strict";
// The two pages Nilku draws itself: a space's home page, and notes.

const MAX_TILES = 15; // five across, three down
let editingHome = false;

function homePage() {
  const space = S.spaces.find((s) => s.id === S.space);
  const save = (list) => send("shortcuts", { list });
  const page = el("div", { className: "home" });
  const search = el("button", { className: "ask", textContent: "Search or enter an address" });
  search.onclick = () => openBar("new");

  const grid = el("div", { className: "tiles" });
  S.shortcuts.forEach((c, i) => {
    const t = el("div", { className: "tile" });
    const go = el("button", { className: "go", title: c.name }, mark(c.url, c.name), el("span", { textContent: c.name }));
    go.onclick = () => editingHome ? form(i) : send("shortcut", { url: c.url });
    t.append(go);
    if (editingHome) {
      const move = (by, label, d) => {
        const b = el("button", { className: "mv", title: label, ariaLabel: `${label}: ${c.name}` }, icon(d));
        b.disabled = !S.shortcuts[i + by];
        b.onclick = () => { const l = [...S.shortcuts]; [l[i], l[i + by]] = [l[i + by], l[i]]; save(l); };
        return b;
      };
      const x = el("button", { title: "Remove", ariaLabel: "Remove " + c.name }, icon(ICON.close));
      x.onclick = () => save(S.shortcuts.filter((_, n) => n !== i));
      t.append(el("div", { className: "tools" }, move(-1, "Move earlier", "M10 3 5 8l5 5"), x, move(1, "Move later", "m6 3 5 5-5 5")));
    }
    grid.append(t);
  });
  if (S.shortcuts.length < MAX_TILES && (editingHome || !S.shortcuts.length)) {
    const add = el("button", { className: "go add" }, icon("M8 3v10M3 8h10"), el("span", { textContent: "Add" }));
    add.onclick = () => form(-1);
    grid.append(el("div", { className: "tile" }, add));
  }

  const slot = el("div");
  function form(i) {
    const c = S.shortcuts[i] || { name: "", url: "" };
    const name = el("input", { value: c.name, placeholder: "Name", maxLength: 24, ariaLabel: "Name" });
    const url = el("input", { value: c.url, placeholder: "Address", spellcheck: false, ariaLabel: "Address" });
    const f = el("form", { className: "tileform" }, name, url, el("button", { textContent: i < 0 ? "Add" : "Save" }));
    f.onsubmit = (e) => {
      e.preventDefault();
      if (!url.value.trim()) return url.focus();
      const item = { name: name.value.trim() || host(url.value), url: url.value.trim() };
      const l = [...S.shortcuts];
      if (i < 0) l.push(item); else l[i] = item;
      save(l);
    };
    slot.replaceChildren(f);
    name.focus();
  }

  const edit = el("button", { className: "edit", textContent: editingHome ? "Done" : "Edit shortcuts" });
  edit.onclick = () => { editingHome = !editingHome; drawStage(true); };
  page.append(el("h1", { textContent: space.name }), search, grid, slot, edit);
  return page;
}

// ---- notes ----------------------------------------------------------------

let notesEl = null, openNote = null, noteTimer = null;
const noteTitle = (n) => n.text.split("\n")[0].trim().slice(0, 60) || "Empty note";

function flushNote() {
  if (!noteTimer) return;
  clearTimeout(noteTimer.t);
  const n = noteTimer.n;
  noteTimer = null;
  send("note", { id: n.id, text: n.text });
}

function notesPage() {
  const list = el("ul", { className: "notelist" });
  const text = el("textarea", { placeholder: "Write something. The first line is the title.", ariaLabel: "Note" });
  const foot = el("div", { className: "notefoot" });
  const add = el("button", { className: "addnote" }, icon("M8 3v10M3 8h10"), "New note");
  add.onclick = () => {
    flushNote();
    const n = { id: 1 + Math.floor(Math.random() * 2 ** 31), text: "" };
    S.notes.list.push(n);
    openNote = n.id;
    send("note", { id: n.id, text: "" });
    drawNotes();
    text.focus();
  };
  text.oninput = () => {
    let n = S.notes.list.find((x) => x.id === openNote);
    if (!n) { const t = text.value; add.onclick(); n = S.notes.list.at(-1); n.text = text.value = t; }
    n.text = text.value;
    if (noteTimer) clearTimeout(noteTimer.t);
    noteTimer = { n, t: setTimeout(flushNote, 500) };
    titles();
  };
  text.onblur = flushNote;
  const gate = el("form", { className: "gate", hidden: true });
  const titles = () => list.replaceChildren(...[...S.notes.list].reverse().map((n) => {
    const b = el("button", { textContent: noteTitle(n), className: n.id === openNote ? "on" : "" });
    b.onclick = () => { flushNote(); openNote = n.id; drawNotes(); text.focus(); };
    return el("li", {}, b);
  }));
  const main = el("div", { className: "notes" }, el("nav", {}, add, list), el("div", { className: "paper" }, text, foot));
  notesEl = el("div", { className: "notewrap" }, main, gate);
  notesEl.parts = { list, text, foot, gate, main, titles };
  drawNotes();
  return notesEl;
}

function askPass(title, body, action, extra = []) {
  const { gate } = notesEl.parts;
  const shape = title + S.notes.error;
  if (!gate.hidden && gate.shape === shape && !gate.sent) return;
  gate.shape = shape;
  gate.sent = false;
  const pass = el("input", { type: "password", autocomplete: "off", placeholder: "Passphrase", ariaLabel: "Passphrase" });
  const go = el("button", { textContent: action });
  gate.replaceChildren(el("strong", { textContent: title }), el("p", { textContent: body }), pass, go,
    el("p", { className: "bad", textContent: S.notes.error }), ...extra);
  gate.onsubmit = (e) => {
    e.preventDefault();
    if (!pass.value) return;
    go.disabled = true;
    go.textContent = "Working…";
    flushNote();
    gate.asking = false;
    gate.sent = true;
    send("unlocknotes", { pass: pass.value });
  };
  gate.hidden = false;
  notesEl.parts.main.hidden = true;
  pass.focus();
}

const focusNotes = () => (notesEl.parts.main.hidden ? notesEl.parts.gate.querySelector("input") : notesEl.parts.text).focus();

function drawNotes() {
  if (!notesEl) return;
  const { text, foot, gate, main, titles } = notesEl.parts;
  if (S.notes.state === "locked") {
    let sure = false;
    const erase = el("button", { type: "button", className: "link", textContent: "Forgot it? Delete these notes" });
    erase.onclick = () => { if (sure) send("erasenotes"); sure = true; erase.textContent = "Click again to delete every saved note"; };
    return askPass("Your notes are locked", "Only your passphrase can open them.", "Unlock", [erase]);
  }
  if (S.notes.state === "temporary" && S.notes.error) gate.asking = true;
  if (gate.asking) return protect();
  gate.hidden = true;
  main.hidden = false;
  if (!S.notes.list.some((n) => n.id === openNote)) openNote = S.notes.list.length ? S.notes.list.at(-1).id : null;
  const n = S.notes.list.find((x) => x.id === openNote);
  if (text.value !== (n ? n.text : "") && !noteTimer) text.value = n ? n.text : "";
  titles();
  const act = (label, fn) => { const b = el("button", { textContent: label }); b.onclick = fn; return b; };
  foot.replaceChildren(el("span", {
    textContent: S.notes.state === "saved" ? "Saved and encrypted" : "Not saved: gone when you quit",
  }));
  if (S.notes.state === "temporary") foot.append(act("Keep notes", () => { gate.asking = true; protect(); }));
  if (n) {
    foot.append(
      act("Copy", () => { text.select(); document.execCommand("copy"); nilku.toast("Copied"); }),
      act("Export", () => { flushNote(); send("exportnote", { id: n.id }); }),
      act("Delete", () => { if (noteTimer) { clearTimeout(noteTimer.t); noteTimer = null; } send("deletenote", { id: n.id }); }));
  }
  if (S.notes.state === "saved") foot.append(act("Lock", () => { flushNote(); send("locknotes"); }));

  function protect() {
    const cancel = el("button", { type: "button", className: "link", textContent: "Not now" });
    cancel.onclick = () => { gate.asking = false; S.notes.error = ""; drawNotes(); };
    askPass("Keep your notes", "They are saved on this computer, encrypted with a passphrase of 10 or more characters. If you forget it, nobody can open them, including us.", "Encrypt and save", [cancel]);
  }
}
