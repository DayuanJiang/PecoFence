// The test plugin of plugin-events.ps1 (PecoFence 0.5.7): the events of a light plugin's view.
// The rows, as the steps name them:
//   0 a header without an id
//   1 to 4 four rows that can be dragged into another order (draggable), in the order kept here
//   5 a row with both drag and draggable: it is dragged out, not put in order
//   6 what the plugin got last and the order now
// A timer shows the view again every second with a count that grew.
let last = "-", order = ["a", "b", "c", "d"], n = 0;

function draw() {
  pf.show({ rows: [
    { text: "Put these in order", bold: true },
    ...order.map((id) => ({ text: "item " + id, id, draggable: true })),
    { text: "dragged out", id: "both", draggable: true, drag: { text: "dragged out of the fence" } },
    { text: "event: " + last + " | order=" + order.join(",") + " n=" + n, color: "gray" },
  ] });
}

pf.on("start", draw);
pf.on("reorder", (e) => {
  const from = order.indexOf(e.id);
  if (from >= 0) {
    order.splice(from, 1);
    const to = e.before === null ? order.length : order.indexOf(e.before);
    order.splice(to < 0 ? order.length : to, 0, e.id);
  }
  last = "reorder " + e.id + " before " + e.before;
  draw();
});
pf.on("click", (e) => { last = "click " + e.id; draw(); });
pf.on("dragend", (e) => { last = "dragend " + e.row; draw(); });
pf.every(1, () => { n++; draw(); });
