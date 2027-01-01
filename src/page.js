// Runs inside web pages. It can ask for the fixed list of shortcuts in main.rs
// (PAGE_KEYS), and say that a link to a short video was clicked. It never reads
// or sends anything else about the page.
(() => {
  const post = window.ipc && window.ipc.postMessage.bind(window.ipc);
  if (!post) return;
  addEventListener("pointerdown", () => post("focus"), { capture: true, passive: true });
  if (SHORTS_IN_MINI && /(^|\.)(youtube|instagram)\.com$/.test(location.hostname)) {
    addEventListener("click", (e) => {
      if (e.button || !e.isTrusted || /^\/(shorts|reels?)\//.test(location.pathname)) return;
      const a = e.target.closest && e.target.closest("a[href]");
      if (!a || !/^\/(shorts|reels?)\/./.test(a.pathname) || a.origin !== location.origin) return;
      e.preventDefault();
      e.stopImmediatePropagation();
      post("short " + a.href);
    }, true);
  }
  if (/Mac/.test(navigator.platform)) return; // macOS uses the menu bar instead
  const plain = { t: "newtab", l: "address", w: "close", r: "reload", s: "sidebar",
    "=": "zoomin", "+": "zoomin", "-": "zoomout", "0": "zoomreset",
    "[": "back", "]": "forward", tab: "next" };
  const shift = { t: "reopen", d: "split", m: "mini", h: "home", n: "notes", tab: "prev", "+": "zoomin" };
  const both = { arrowright: "spacenext", arrowleft: "spaceprev" };
  addEventListener("keydown", (e) => {
    const k = e.key.toLowerCase();
    let action;
    if (e.ctrlKey && e.altKey) action = both[k];
    else if (e.ctrlKey) {
      action = (e.shiftKey ? shift : plain)[k] || (/^[1-9]$/.test(k) && !e.shiftKey ? "tab" + k : undefined);
    } else if (e.altKey) {
      action = /^[1-9]$/.test(k) ? "space" + k : { arrowleft: "back", arrowright: "forward" }[k];
    }
    if (!action) return;
    e.preventDefault();
    e.stopImmediatePropagation();
    post(action);
  }, true);
})();
