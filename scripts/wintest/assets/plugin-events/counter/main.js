// The test plugin of plugin-events.ps1 (PecoFence 0.5.7) for quick presses on a plugin that
// has no handler for dblclick: every press is a click. Its rows:
//   0 a plain row with an id
//   1 a to-do
//   2 a row of cells with one button
//   3 how many clicks the plain row and the button got, how often the to-do turned over, and
//     the presses and releases heard
const heard = { plus: 0, todo: 0, cell: 0, down: 0, up: 0 };
let done = false;

function draw() {
  pf.show({ rows: [
    { text: "+1", id: "plus" },
    { text: "To-do", id: "todo", todo: done },
    { cells: [{ text: "+1", id: "cell" }] },
    { text: "event: " + Object.keys(heard).map((k) => k + "=" + heard[k]).join(" "), color: "gray" },
  ] });
}

pf.on("click", (e) => { heard[e.id]++; draw(); });
pf.on("change", (e) => { done = e.value; heard.todo++; draw(); });
pf.on("pointerdown", () => { heard.down++; draw(); });
pf.on("pointerup", () => { heard.up++; draw(); });
pf.on("start", draw);
