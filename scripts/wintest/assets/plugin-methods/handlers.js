// The methods of the test plugins of tests/plugin-methods.ps1: main.js of the light one, a
// script of the web one's page.
let calls = 0;
let release;
pf.methods.handle("echo", async ({ text }) => {
  await Promise.resolve();
  calls++;
  return text;
});
pf.methods.handle("state", () => ({ calls, waiting: Boolean(release) }));
pf.methods.handle("hold", () => new Promise(resolve => { release = resolve; }));
pf.methods.handle("release", () => {
  release("first");
  release = undefined;
  return "second";
});
pf.methods.handle("conflict", () => {
  throw Object.assign(new Error("Unsaved draft"), { code: "draft_conflict" });
});
pf.methods.handle("invalid", () => 17);
pf.methods.handle("empty", () => null);
pf.methods.handle("noResult", () => undefined);
pf.methods.handle("nonFinite", () => ({value: NaN}));
pf.methods.handle("deepResult", () => Array.from({length: 140}).reduce(value => [value], null));
pf.methods.handle("opaqueError", () => { throw Object.create(null); });
pf.methods.handle("serializeOnce", () => {
  let serializations = 0;
  return { toJSON() { return String(++serializations); } };
});
pf.methods.handle("gesture", async () => {
  try { await pf.data.reveal("test.txt"); return "revealed"; }
  catch (e) { if (!String(e.message).includes("click")) return "wrong refusal"; }
  try { await pf.launch.open("no-such-test-entry"); }
  catch (e) { return String(e.message); }
  return "allowed";
});
// 30 ms of work: twenty of these at once are more than a plugin may use in a second.
pf.methods.handle("work", () => {
  const end = Date.now() + 30;
  while (Date.now() < end);
  return "done";
});
// Never comes back.
pf.methods.handle("spin", () => { for (;;); });
if (typeof document === "undefined") pf.show({ rows: [{ text: "Methods" }] });
