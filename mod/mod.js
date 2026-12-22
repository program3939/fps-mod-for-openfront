"use strict";
// FPS mod for OpenFront. Runs in the Steam app's main process, before its main.js.
// Does exactly two things:
//   1. HUD: turns on the game's own "reduce motion" mode during a match, so the
//      interface is not repainted all the time.
//   2. Log: identical warnings are written at most 5 times per 10 seconds.
// No access to game state, input or network. Every error in here is swallowed:
// better to run the game without the mod than not at all.
// Turn it off without uninstalling: environment variable OPENFRONT_FPS_MOD=0

const PAGE = "app://openfront/";
const WINDOW_MS = 10_000;
const MAX_SAME = 5;
const MAX_KEYS = 500;

// Only during a match: all menu animations stay as they are. If the player turned
// the mode on themselves, it is not turned off afterwards.
//
// Without a frame limit (VSync off in the driver) the mode caused 200-300 ms
// hitches in testing. So the mod measures the frame rate first and leaves the
// mode off in that case.
const PAGE_SCRIPT = `(() => {
  if (window.__fpsMod) return;
  const root = document.documentElement, body = document.body;
  const state = window.__fpsMod = { ours: false, capped: null };
  let measuring = false;
  const measure = () => {
    measuring = true; let n = 0, last = 0, short = 0;
    const step = () => {
      const t = performance.now();
      if (n > 0 && t - last < 2.3) short++;
      last = t;
      if (++n <= 300) return requestAnimationFrame(step);
      state.capped = short < 30; measuring = false; sync();
    };
    // The frame rate means nothing while the match is still loading.
    setTimeout(() => requestAnimationFrame(step), 8000);
  };
  const sync = () => {
    const inGame = body.classList.contains("in-game");
    if (!inGame) { state.capped = null; if (state.ours) { state.ours = false; root.classList.remove("reduce-motion"); } return; }
    if (state.capped === null) { if (!measuring) measure(); return; }
    if (state.capped && !root.classList.contains("reduce-motion")) { state.ours = true; root.classList.add("reduce-motion"); }
  };
  const mo = new MutationObserver(sync);
  for (const el of [body, root]) mo.observe(el, { attributes: true, attributeFilter: ["class"] });
  sync();
})()`;

function createLimiter(now = Date.now) {
  const seen = new Map();
  return (message) => {
    const t = now();
    const e = seen.get(message);
    if (e !== undefined && t - e.since < WINDOW_MS) return ++e.count <= MAX_SAME;
    if (seen.size >= MAX_KEYS) seen.clear();
    seen.set(message, { since: t, count: 1 });
    return true;
  };
}

function limitConsoleListener(contents) {
  const allow = createLimiter();
  const on = contents.on;
  contents.on = function (event, listener) {
    if (event !== "console-message") return on.call(this, event, listener);
    return on.call(this, event, function (ev, level, message, ...rest) {
      // Always let real errors (level 3) through.
      if (level === 2 && !allow(String(message))) return;
      return listener.call(this, ev, level, message, ...rest);
    });
  };
}

function install(electron, log = () => {}) {
  electron.app.on("web-contents-created", (_e, contents) => {
    try {
      limitConsoleListener(contents);
      contents.on("dom-ready", () => {
        const url = contents.getURL();
        if (!url.startsWith(PAGE) || url.startsWith(PAGE + "__")) return;
        contents.executeJavaScript(PAGE_SCRIPT).then(() => log("[fps-mod] active"), () => {});
      });
    } catch { /* the game keeps running without the mod */ }
  });
}

module.exports = { install, createLimiter, limitConsoleListener };

if (process.versions.electron && process.type === "browser" && process.env.OPENFRONT_FPS_MOD !== "0") {
  try { install(require("electron"), (m) => console.log(m)); } catch { /* see above */ }
}
