// The test plugin of plugin-beside.ps1: rows side by side (`beside: true`). Row 0 says what the
// plugin got last and what the two boxes hold; rows 1 and 2 are two text boxes in one line (the
// right one taller); row 3 stands under them; rows 4 to 6 are a line of three (two buttons, a
// clickable row, a blurred row); after a separator, rows 8 and 9 are a line at the top of the
// rows that scroll, and thirty rows follow.
let last = "-";
const boxes = { left: "", right: "" };

function draw() {
  const rows = [
    { text: "event: " + last + " | left=" + boxes.left + " right=" + boxes.right, color: "gray" },
    { input: { type: "text", id: "left", lines: 3, value: boxes.left, placeholder: "Left box" } },
    { input: { type: "text", id: "right", lines: 5, value: boxes.right, placeholder: "Right box" }, beside: true },
    { text: "under the two boxes", id: "under" },
    { cells: [{ id: "b1", text: "One" }, { id: "b2", text: "Two" }] },
    { text: "middle", id: "mid", beside: true },
    { text: "secret 1234", blur: true, beside: true },
    { separator: true },
    { text: "pane left", id: "pa", pane: "p" },
    { text: "pane right", id: "pb", beside: true },
  ];
  for (let i = 1; i <= 30; i += 1) rows.push({ text: "item " + i, id: "item" + i });
  pf.show({ rows });
}

pf.on("start", draw);
pf.on("click", (e) => { last = "click " + e.id; draw(); });
pf.on("change", (e) => {
  if (e.id in boxes) boxes[e.id] = e.text;
  last = "change " + e.id;
  draw();
});
pf.on("submit", (e) => { last = "submit " + e.id; draw(); });
