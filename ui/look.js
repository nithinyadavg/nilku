"use strict";
// How Nilku looks. A space stores its own colours and texture ("look");
// everything else ("chrome") is shared. Both end up as CSS variables.

const PRESETS = {
  indigo: { hue: 275, tint: 35 }, marigold: { hue: 78, tint: 50 }, tulsi: { hue: 155, tint: 35 },
  kumkum: { hue: 18, tint: 40 }, sea: { hue: 220, tint: 40 }, stone: { hue: 90, tint: 5 },
  dusk: { hue: 300, tint: 55, hue2: 40, angle: 160 }, lagoon: { hue: 190, tint: 50, hue2: 265, angle: 140 },
  mango: { hue: 95, tint: 60, hue2: 35, angle: 180 }, monsoon: { hue: 235, tint: 25, hue2: 160, angle: 200, texture: "grain", amount: 45 },
};
const LOOK = { hue: 275, tint: 35, hue2: null, angle: 160, texture: "none", amount: 40 };
const CHROME = { mode: "auto", font: "system", text: 13, row: 34, width: 232, radius: 10, side: "left" };
const FONTS = {
  system: "system-ui, sans-serif", rounded: "ui-rounded, 'Varela Round', Nunito, system-ui, sans-serif",
  serif: "ui-serif, Charter, Georgia, serif", mono: "ui-monospace, 'SF Mono', Menlo, Consolas, monospace",
};

const fullLook = (l) => ({ ...LOOK, ...(l && PRESETS[l.preset]), ...l });
const fullChrome = (c) => ({ ...CHROME, ...c });

// 0–100 on the slider; a little colour goes a long way.
const chroma = (tint) => (tint / 100) * 0.14;

function paintSwatch(e, look) {
  const l = fullLook(look);
  e.style.setProperty("--h", l.hue);
  e.style.setProperty("--h2", l.hue2 ?? l.hue);
  e.style.setProperty("--c", chroma(l.tint));
  e.style.setProperty("--angle", l.angle + "deg");
}

const systemDark = matchMedia("(prefers-color-scheme: dark)");
function paint(look, chrome) {
  const b = document.body, l = fullLook(look), c = fullChrome(chrome);
  paintSwatch(b, l);
  b.style.setProperty("--texture", l.texture === "none" ? 0 : l.amount / 100);
  b.dataset.texture = l.texture;
  b.dataset.dark = c.mode === "dark" || (c.mode === "auto" && systemDark.matches);
  b.dataset.side = c.side;
  b.style.setProperty("--font", FONTS[c.font] || FONTS.system);
  b.style.setProperty("--text", c.text + "px");
  b.style.setProperty("--row", c.row + "px");
  b.style.setProperty("--side", c.width + "px");
  b.style.setProperty("--r", c.radius + "px");
}

function setupLook() {
  let look, chrome;
  const now = () => S.spaces.find((s) => s.id === S.space);
  const show = () => { paint(look, chrome); layout(); };
  const begin = () => { look = { ...fullLook(now().look) }; delete look.preset; chrome = { ...fullChrome(S.chrome) }; };
  // Sliders repaint while moving and save when let go.
  const bind = (id, set, save) => {
    $(id).addEventListener("input", (e) => { begin(); set(e.target); show(); });
    $(id).addEventListener("change", (e) => { begin(); set(e.target); save(); });
  };
  const saveLook = () => send("editspace", { look });
  const saveChrome = () => send("chrome", { value: chrome });
  for (const k of ["hue", "tint", "hue2", "angle", "amount"]) bind("l-" + k, (i) => { look[k] = +i.value; }, saveLook);
  bind("l-texture", (i) => { look.texture = i.value; }, saveLook);
  bind("l-two", (i) => { look.hue2 = i.checked ? (look.hue + 70) % 360 : null; }, saveLook);
  for (const k of ["text", "row", "width", "radius"]) bind("c-" + k, (i) => { chrome[k] = +i.value; }, saveChrome);
  for (const k of ["mode", "font", "side"]) bind("c-" + k, (i) => { chrome[k] = i.value; }, saveChrome);
  $("l-presets").replaceChildren(...Object.entries(PRESETS).map(([name, l]) => {
    const b = el("button", { title: name, ariaLabel: name });
    b.dataset.name = name;
    paintSwatch(b, l);
    b.onclick = () => send("editspace", { look: { preset: name } });
    return b;
  }));
  $("l-reset").onclick = () => { send("editspace", { look: { preset: "indigo" } }); send("chrome", { value: {} }); };
  systemDark.addEventListener("change", () => S && paint(now().look, S.chrome));
}

function drawLook(space) {
  const l = fullLook(space.look), c = fullChrome(S.chrome);
  const set = (id, v) => { if (document.activeElement !== $(id) || $(id).type !== "range") $(id).value = v; };
  for (const k of ["hue", "tint", "angle", "amount", "texture"]) set("l-" + k, l[k]);
  set("l-hue2", l.hue2 ?? l.hue);
  $("l-two").checked = l.hue2 !== null;
  $("l-blend").hidden = l.hue2 === null;
  $("l-amountrow").hidden = l.texture === "none";
  for (const k of Object.keys(CHROME)) set("c-" + k, c[k]);
  for (const b of $("l-presets").children) b.classList.toggle("on", b.dataset.name === (space.look || {}).preset);
}
