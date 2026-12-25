// The test plugin of plugin-flex.ps1's case "cells, the wheel and a drag out inside a container"
// (PecoFence 0.5.7). Row 0 says what the plugin got last. The rows, as the steps name them:
//   1 a card (id "tools", wheel: true) that holds
//   2 a row of cells: a button "c1", a slider "vol", a text
//   3 "count N" (id "n", wheel: true)
//   4 "drag me out" (id "file", drags a text out)
//   5 a plain text
let last = "-", vol = 0.4, count = 0;

function draw() {
  pf.show({ rows: [
    { text: "event: " + last + " | vol=" + vol.toFixed(2) + " count=" + count, color: "gray" },
    { id: "tools", wheel: true, style: { flexDirection: "column", gap: 2, padding: 8, borderRadius: 8, border: "1px solid ButtonBorder" }, children: [
      { cells: [{ text: "A cell", id: "c1" }, { slider: vol, id: "vol" }, { text: "plain" }] },
      { text: "count " + count, id: "n", wheel: true },
      { text: "drag me out", id: "file", drag: { text: "dragged out of the card" } },
      { text: "a plain text of the card" },
    ] },
  ] });
}

pf.on("start", draw);
pf.on("click", (e) => { last = "click " + e.id; draw(); });
pf.on("change", (e) => { if (e.id === "vol") vol = e.value; last = "change " + e.id; draw(); });
pf.on("wheel", (e) => { if (e.id === "n") count += e.steps; last = "wheel " + e.id + " " + e.steps; draw(); });
pf.on("dragend", (e) => { last = "dragend " + e.row + " " + e.dropped; draw(); });
