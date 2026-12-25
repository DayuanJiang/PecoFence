// The test plugin of plugin-events.ps1 (PecoFence 0.5.7) for the DOM's pointerdown, pointerup,
// click with where it fell, and contextmenu. Its rows:
//   0 a row with an id and a menu of its own: an entry, and a submenu "More" whose second
//     entry's id carries the number of the view it was shown in ("pick-" + n)
//   1 the last three events it heard (the name, the id, the offsets rounded, the keys as C, S, A
//     or -), how many it heard of each kind, and the views shown (n)
// A timer shows the view again every second.
let log = [], n = 0;
const heard = { pointerdown: 0, pointerup: 0, click: 0, contextmenu: 0, dblclick: 0 };

function draw() {
  const counts = Object.keys(heard).map((k) => k + "=" + heard[k]).join(" ");
  pf.show({ rows: [
    { text: "Press me", id: "row", menu: [{ id: "m", title: "Entry" },
      { title: "More", submenu: [{ id: "first", title: "First" }, { id: "pick-" + n, title: "Pick" }] }] },
    { text: "event: " + log.slice(-3).join(" ; ") + " | " + counts + " n=" + n, color: "gray" },
  ] });
}

for (const name of Object.keys(heard)) {
  pf.on(name, (e) => {
    heard[name]++;
    const where = e.offsetX === undefined ? "" : " " + Math.round(e.offsetX) + "," + Math.round(e.offsetY) +
      " " + (e.ctrlKey ? "C" : "-") + (e.shiftKey ? "S" : "-") + (e.altKey ? "A" : "-");
    log.push(name + " " + e.id + where);
    draw();
  });
}
pf.on("command", (e) => { log.push("command " + e.id + " " + e.via + " " + e.row); draw(); });
pf.on("start", draw);
pf.every(1, () => { n++; draw(); });
