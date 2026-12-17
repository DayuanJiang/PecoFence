// The test plugin of plugin-scroll.ps1 (PecoFence 0.5.7): regions that scroll by themselves and
// overflow: "hidden". The rows of the fence with the long list, as the steps name them:
//   0 what the plugin got last, the views shown (n) and the lines of the log
//   1 the region "list", 100 tall, that holds
//   2, 3 "line 1", "line 2"   4 a text box   5 to 14 "line 3" to "line 12"
//   15 the buttons "Add" (a line more in the log) and "Shorter" (the list has 2 lines, or 12)
//   16 the region "log", 60 tall, whose first row is followed: it stays at its end
//   17.. "log 1" to "log N"
// then a container 30 tall that hides what overflows it ("h1", "h2", "h3") and one that does not
// ("v1", "v2", "v3"), an empty row 50 tall, and a region in a region: "outer", 70 tall, scrolls
// up and down and holds "week", which scrolls sideways (eight days of 80 each: "d1" to "d8"),
// and four rows under it ("u1" to "u4"). A timer shows the view again every second.
let last = "-", n = 0, logs = 3, short = false, box = "";

function draw() {
  const lines = [];
  for (let i = 1; i <= (short ? 2 : 12); i++) {
    lines.push({ text: "line " + i, id: "l" + i });
    if (i === 2) lines.push({ input: { type: "line", id: "box", value: box, placeholder: "a box" } });
  }
  const log = [];
  for (let i = 1; i <= logs; i++) log.push(i === 1 ? { text: "log 1", id: "g1", follow: "log" } : { text: "log " + i, id: "g" + i });
  const three = (p) => [1, 2, 3].map((i) => ({ text: p + i, id: p + i }));
  pf.show({ rows: [
    { text: "event: " + last + " | n=" + n + " logs=" + logs + " box=" + box, color: "gray" },
    { id: "list", style: { height: 100, overflowY: "auto", flexDirection: "column", border: "1px solid ButtonBorder" }, children: lines },
    { cells: [{ text: "Add", id: "add" }, { text: "Shorter", id: "short" }] },
    { id: "log", style: { height: 60, overflowY: "auto", flexDirection: "column" }, children: log },
    { style: { height: 30, overflow: "hidden", borderRadius: 10, flexDirection: "column", backgroundColor: "ButtonFace" }, children: three("h") },
    { style: { height: 30, flexDirection: "column" }, children: three("v") },
    { style: { height: 50 }, children: [] },
    { id: "outer", style: { height: 70, overflowY: "auto", flexDirection: "column" }, children: [
      // (The sideways bar lies over the region's bottom 11 px: the padding keeps a row of one
      // line clear of it, as the rule book tells plugin authors.)
      { id: "week", style: { overflowX: "auto", flexDirection: "row", flexShrink: 0, paddingBottom: 12 },
        children: [1, 2, 3, 4, 5, 6, 7, 8].map((i) => ({ text: "day " + i, id: "d" + i, style: { width: 80, flexShrink: 0 } })) },
      ...[1, 2, 3, 4].map((i) => ({ text: "under " + i, id: "u" + i })),
    ] },
  ] });
}

pf.on("start", draw);
pf.on("click", (e) => {
  if (e.id === "add") logs++;
  if (e.id === "short") short = !short;
  last = "click " + e.id;
  draw();
});
pf.on("text", (e) => { box = e.value; last = "text " + e.id; draw(); });
pf.every(1, () => { n++; draw(); });
