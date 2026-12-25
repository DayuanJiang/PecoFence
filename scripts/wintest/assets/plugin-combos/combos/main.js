// The test plugin of plugin-combos.ps1 (PecoFence 0.5.7): what no single part of the light view
// owns. The last row says what the plugin got last and what it counted. The rows, as the steps
// name them (their places in the view while one hidden row stands in the container):
//   0 a container that holds only rows that are not shown, one or two of them by turns: every
//     row after it changes its place in the view and stays where it is on the screen
//   2 "go": a row with an id          3 a row of two cells, "a" and "b"
//   4 a one-line box                  5 "gone": the wheel over it takes it out of the view
//   6 "back": puts "gone" back        7 "slow": 30 ms for every turn of the wheel over it
//   8, 9, 10 a text in opaque red, in half opaque red, in the fence's own colour
//   11 three cells in the same three colours (the third, which has no colour of its own, says
//      appearance: "none": a command cell's plate would lie under its text alone)
//   12 a drawing: a red square, a half opaque red one, one with a fill that is not read
// The wheel over "go", "a" and the box turns the view over (one hidden row more, or one fewer).
// A timer takes 20 ms every second.
let last = "-", flips = 0, clicks = 0, cancels = 0, gone = false, slow = 0, ticks = 0, box = "";
const burn = (ms) => { const t = Date.now(); while (Date.now() - t < ms) {} };

function draw() {
  const hidden = [];
  for (let i = 0; i <= flips % 2; i++) hidden.push({ text: "not shown", style: { display: "none" } });
  const red = "#ff0000", half = "#ff000080";
  pf.show({ rows: [
    { style: { flexDirection: "column" }, children: hidden },
    { text: "go", id: "go", wheel: true },
    { cells: [{ text: "a", id: "a", wheel: true }, { text: "b", id: "b" }] },
    { id: "qrow", wheel: true, input: { type: "line", id: "q", value: box, placeholder: "type here" } },
    ...(gone ? [] : [{ text: "gone", id: "gone", wheel: true }]),
    { text: "back", id: "back" },
    { text: "slow", id: "slow", wheel: true },
    { text: "MMMMMMMM", id: "c1", color: red },
    { text: "MMMMMMMM", id: "c2", color: half },
    { text: "MMMMMMMM", id: "c3" },
    { cells: [{ text: "MMMMMMMM", id: "d1", color: red }, { text: "MMMMMMMM", id: "d2", color: "rgb(255 0 0 / 50%)" }, { text: "MMMMMMMM", id: "d3", appearance: "none" }] },
    { tip: "three squares", canvas: { height: 30, draw: [
      { rect: [10, 5, 20, 20], fill: red }, { rect: [50, 5, 20, 20], fill: half }, { rect: [90, 5, 20, 20], fill: "#f00" },
    ] } },
    // Last, so that a longer text here moves no other row.
    { text: "event: " + last + " | flips=" + flips + " clicks=" + clicks + " cancels=" + cancels + " gone=" + (gone ? 1 : 0) + " slow=" + slow + " ticks=" + ticks + " box=" + box },
  ] });
}

pf.on("wheel", (e) => {
  if (e.id === "slow") { burn(30); slow += Math.abs(e.steps); }
  else if (e.id === "gone") gone = true;
  else flips++;
  last = "wheel " + e.id;
  draw();
});
pf.on("click", (e) => { clicks++; if (e.id === "back") gone = false; last = "click " + e.id; draw(); });
pf.on("pointercancel", (e) => { cancels++; last = "pointercancel " + (e && e.id); draw(); });
pf.on("text", (e) => { box = e.text; last = "text " + e.id; draw(); });
pf.every(1, () => { burn(20); ticks++; });
pf.on("start", draw);
