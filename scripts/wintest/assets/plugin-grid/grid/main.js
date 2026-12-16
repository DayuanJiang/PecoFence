// The test plugin of plugin-grid.ps1 (PecoFence 0.5.7): a CSS grid, a row placed by hand, and
// aspectRatio. The rows of the fence, as the steps name them:
//   0 what the plugin got last
//   1 a grid of seven equal columns, 2 px apart, that holds
//   2 a badge placed by hand in the grid's top left corner (written first, painted last)
//   3 to 16 fourteen days "d1" to "d14"
//   17 a column that holds
//   18 a box 160 wide with the ratio 16 / 9
let last = "-";

function draw() {
  const days = [];
  for (let d = 1; d <= 14; d++) days.push({ text: String(d), id: "d" + d });
  pf.show({ rows: [
    { text: "event: " + last, color: "gray" },
    { style: { display: "grid", gridTemplateColumns: "repeat(7, 1fr)", gap: 2 }, children: [
      { text: "!", id: "badge", style: { position: "absolute", top: 0, left: 0, backgroundColor: "#cc3333", color: "#ffffff" } },
      ...days,
    ] },
    { style: { flexDirection: "column" }, children: [
      { id: "ratio", style: { width: 160, aspectRatio: "16 / 9", backgroundColor: "#3366cc" }, children: [] },
    ] },
  ] });
}

pf.on("start", draw);
pf.on("click", (e) => { last = "click " + e.id; draw(); });
