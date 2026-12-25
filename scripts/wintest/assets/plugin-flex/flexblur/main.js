// The test plugin of plugin-flex.ps1 for a blur that a later view turns on (PecoFence 0.5.7).
// The rows of the fence, as the steps name them:
//   0 "turn" (a click turns the blur on)   1 a container, 2 the text in it, cut to an ellipsis
//   3 a container, 4 the plain text in it  5 what the plugin shows now
"use strict";
let blur = false;
const cut = { flex: 1, minWidth: 0, overflow: "hidden", whiteSpace: "nowrap", textOverflow: "ellipsis" };
function draw() {
  pf.show({ rows: [
    { id: "turn", text: "turn the blur on" },
    { style: { flexDirection: "row", gap: 8 }, children: [
      { id: "a", text: "secret 1234 in a container, cut to an ellipsis where its room ends", blur, style: cut }] },
    { style: { flexDirection: "row", gap: 8 }, children: [{ id: "b", text: "secret 5678", blur }] },
    { text: "event: blur " + (blur ? "on" : "off"), color: "gray" },
  ] });
}
pf.on("start", draw);
pf.on("click", (e) => { if (e.id === "turn") { blur = true; draw(); } });
