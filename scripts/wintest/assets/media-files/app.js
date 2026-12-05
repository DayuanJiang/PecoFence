// The test web plugin of tests/plugin-media-files.ps1: each window.t.* tries one of the new
// things and answers with what happened, as text the steps read over CDP.
"use strict";
const settle = (p, ms = 8000) => Promise.race([p, new Promise((ok) => setTimeout(() => ok("pending"), ms))]);
const why = (e) => "error " + (e && e.message ? e.message : String(e));
const out = (text) => { document.getElementById("out").textContent = text; return text; };
window.violations = [];
document.addEventListener("securitypolicyviolation", (e) => window.violations.push(e.effectiveDirective + " " + e.blockedURI));
window.keys = [];
if (window.pf) pf.on("mediakey", (k) => { window.keys.push(k); out("media keys: " + window.keys.join(" ")); });
document.getElementById("who").textContent = location.host + (window.pf ? "" : " (no pf)");
const hex = (buf) => [...new Uint8Array(buf)].map((b) => b.toString(16).padStart(2, "0")).join("");
// Loads a media address in an <audio>: its duration, or why it did not load.
const load = (src, el, ms = 12000) => settle(new Promise((ok) => {
  const a = el || new Audio();
  a.onloadedmetadata = () => ok("loaded " + a.duration.toFixed(1));
  a.onerror = () => ok("media error " + (a.error ? a.error.code : "?"));
  a.src = src;
}), ms);

window.t = {
  has: () => ["folder.url", "folder.pickFile", "mediakeys"].map((n) => n.split(".").reduce((o, k) => o && o[k], window.pf)).map((f) => typeof f).join(),
  // pickFile is started and its answer kept: the steps answer the dialog meanwhile.
  pickStart: (kinds) => { window.picked = "waiting"; try { pf.folder.pickFile(kinds).then((p) => (window.picked = "ok " + p), (e) => (window.picked = why(e))); } catch (e) { window.picked = why(e); } return 1; },
  url: (path) => pf.folder.url(path).then((u) => "ok " + u, why),
  read: (path) => pf.folder.read(path).then((s) => "ok " + String(s).slice(0, 80), why),
  list: (path) => pf.folder.list(path).then((l) => "ok " + l.items.map((i) => i.name).sort().join(","), why),
  write: (path, text) => pf.folder.write(path, text).then(() => "ok", why),
  // A long file in the page's <audio>: the whole duration, a seek near the end, playing to the end.
  play: async (path) => {
    const u = await pf.folder.url(path), a = document.getElementById("player");
    const loaded = await load(u, a);
    if (!loaded.startsWith("loaded")) return out(loaded);
    a.muted = true;
    a.currentTime = Math.max(0, a.duration - 2);
    const ended = settle(new Promise((ok) => { a.onended = () => ok("ended"); }), 10000);
    try { await a.play(); } catch (e) { return out(loaded + " play " + why(e)); }
    return out(loaded + " seek " + a.currentTime.toFixed(1) + " " + (await ended));
  },
  whole: async (path) => {
    const r = await fetch(await pf.folder.url(path)), b = await r.arrayBuffer();
    return r.status + " " + b.byteLength + " " + r.headers.get("content-type") + " " + hex(await crypto.subtle.digest("SHA-256", b));
  },
  range: async (path, range) => {
    const r = await fetch(await pf.folder.url(path), { headers: { Range: range } }), b = await r.arrayBuffer();
    return r.status + " " + b.byteLength + " " + r.headers.get("content-range");
  },
  picture: async (path) => {
    const u = await pf.folder.url(path), i = document.getElementById("cover");
    return settle(new Promise((ok) => { i.onload = () => ok("loaded " + i.naturalWidth + "x" + i.naturalHeight); i.onerror = () => ok("picture error"); i.src = u; }));
  },
  // streams: a media element at an address of the page's choice; a script's own request to it.
  stream: (src) => load(src).then((r) => out("stream " + src + ": " + r)),
  // The same, started and its answer kept: the steps look at the screen meanwhile.
  streamStart: (src) => { window.streamed = null; load(src, null, 40000).then((r) => (window.streamed = out("stream " + src + ": " + r))); return 1; },
  fetchIt: (src) => settle(fetch(src, { mode: "no-cors" }).then(() => "loaded", (e) => "refused " + e.name)),
  image: (src) => settle(new Promise((ok) => { const i = new Image(); i.onload = () => ok("loaded"); i.onerror = () => ok("refused"); i.src = src; })),
  keysOn: (on) => pf.mediakeys(on).then(() => "ok", why),
  http: (url) => pf.http.get(url).then((r) => "ok " + r.status, why),
};
out("app.js ran");
