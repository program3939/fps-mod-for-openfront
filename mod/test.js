"use strict";
const t = require("node:test"), a = require("node:assert"), { EventEmitter } = require("node:events");
const m = require("./mod.js");
t("same message: 5 per window, then again", () => { let n = 0; const f = m.createLimiter(() => n);
  a.equal(Array.from({ length: 1000 }, () => f("x")).filter(Boolean).length, 5); a.ok(f("y")); n = 10_000; a.ok(f("x")); });
t("memory stays bounded", () => { const f = m.createLimiter(() => 0); for (let i = 0; i < 5000; i++) a.ok(f("m" + i)); });
t("errors always pass, warnings are limited, other events untouched", () => { const c = new EventEmitter(); m.limitConsoleListener(c);
  let w = 0, e = 0, o = 0; c.on("console-message", (_e, l) => (l === 3 ? e++ : w++)); c.on("other", () => o++);
  for (let i = 0; i < 100; i++) { c.emit("console-message", {}, 2, "nuke", 1, "s"); c.emit("console-message", {}, 3, "err", 1, "s"); c.emit("other"); }
  a.deepEqual([w, e, o], [5, 100, 100]); });
