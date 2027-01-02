// What the main.js of a file manager's plugin has: `pf.fileManager.folder(fn)`, `console`, and
// nothing that reaches PecoFence, Windows or the network. Runs before it.
"use strict";
((log) => {
  let read;
  const fileManager = Object.freeze({
    folder(fn) {
      if (typeof fn !== "function") throw new TypeError("pf.fileManager.folder takes a function");
      read = fn;
    },
  });
  Object.defineProperty(globalThis, "pf", { value: Object.freeze({ fileManager }) });
  const text = (v) => { try { return typeof v === "string" ? v : v instanceof Error ? String(v) : JSON.stringify(v) ?? String(v); } catch { return String(v); } };
  const say = (level) => (...args) => log(level, args.map(text).join(" ").slice(0, 2000));
  globalThis.console = Object.fromEntries(["log", "info", "warn", "error", "debug"].map((k) => [k, say(k)]));
  return (answer, window) => {
    if (!read) throw new Error("main.js did not call pf.fileManager.folder");
    const path = read(answer, window);
    if (path == null || path === "") return null;
    if (typeof path !== "string") throw new TypeError("pf.fileManager.folder: the function returns a path, or null");
    return path;
  };
})
