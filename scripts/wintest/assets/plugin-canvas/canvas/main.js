// The test plugin of plugin-canvas.ps1 (PecoFence 0.5.7): SVG's shapes in a canvas.
// The first canvas, in its own units (the steps find its top left by the blue square there):
//   a ring of 65 %: a circle at (50, 50) of radius 36 whose dash covers 65 % of it, from
//   3 o'clock clockwise, with "65%" in its middle;
//   a red triangle (110,90 140,20 170,90);
//   a magenta square with a square hole (even-odd), from (190, 20) to (250, 80).
//   a bar from (10, 93) to (290, 99) filled with a gradient from red to blue;
//   a cyan bar turned a quarter about (270, 47): it stands from (267, 39) to (273, 55);
//   two circles with an id that overlap: "under" round (300, 30) and "over" round (320, 30),
//   each of radius 20; a click on one is a click with its id;
//   two green squares at (173, 24) and (253, 62), 14 wide: the first with a transparent
//   outline, the second with an outline in a colour that is not read.
// The second canvas has 200 paths, which move a little every second. After a click on the row
// "groups" 96 of them stand in 8 groups of 12, each cut to a circle and faded a little (8
// layers, as many as a canvas gets), and the others are drawn as before.
// The third canvas has SVG's groups (the steps find its top left by the yellow square there):
//   a red square from (20, 5) to (80, 65) cut to a disc of radius 30 about its middle;
//   a blue square from (60, 5) to (120, 65) cut 15 at its top and its bottom, over the disc;
//   a green square from (140, 5) to (180, 45) with a black one at half strength over it;
//   a magenta square that its group moves to (200, 20), 20 wide;
//   a circle "in" of radius 15 that its group moves to (260, 35) and cuts to its left half;
//   a red square, 10 wide, in a group in a group: it stands at (305, 15), twice as large.
let n = 0, clicked = "-", grouped = false;

// The first steps in 8 groups of a sixteenth of them, each a layer: cut to a circle wider than
// what it holds, and faded. The other steps follow as they are.
function layers(steps) {
  const groups = [], each = Math.floor(steps.length / 16);
  for (let i = 0; i < 8; i++) {
    groups.push({ g: steps.slice(i * each, (i + 1) * each), clipPath: "circle(120%)", opacity: 0.9 });
  }
  return groups.concat(steps.slice(8 * each));
}

function draw() {
  const around = 2 * Math.PI * 36;
  const wedges = [];
  for (let i = 0; i < 200; i++) {
    const x = 4 + (i % 50) * 7, y = 4 + Math.floor(i / 50) * 13 + (n % 2);
    wedges.push({ path: "M " + x + " " + y + " l 6 0 q -1 6 -3 9 z", fill: i % 2 ? "#2060c0" : "#c06020" });
  }
  pf.show({ rows: [
    { canvas: { height: 100, draw: [
      { rect: [0, 0, 6, 6], fill: "#0000ff", color: "#0000ff" },
      { circle: [50, 50, 36], stroke: "#00ff00", strokeWidth: 8,
        strokeDasharray: [0.65 * around, around] },
      { text: "65%", at: [50, 50], size: 16, textAnchor: "middle", dominantBaseline: "central" },
      { polygon: "110,90 140,20 170,90", fill: "#ff0000" },
      { path: "M 190 20 H 250 V 80 H 190 Z M 205 35 H 235 V 65 H 205 Z", fill: "#ff00ff", fillRule: "evenodd" },
      { rect: [10, 93, 280, 6], fill: "linear-gradient(90deg, #ff0000, #0000ff)" },
      { rect: [262, 44, 16, 6], fill: "#00ffff", transform: "rotate(90 270 47)" },
      { circle: [300, 30, 20], fill: "#808080", id: "under", tip: "the lower one" },
      { circle: [320, 30, 20], fill: "#404040", id: "over" },
      { rect: [173, 24, 14, 14], fill: "#00ff00", color: "transparent" },
      { rect: [253, 62, 14, 14], fill: "#00ff00", color: "no colour" },
    ] } },
    { canvas: { height: 60, draw: grouped ? layers(wedges) : wedges } },
    { canvas: { height: 70, draw: [
      { rect: [0, 0, 6, 6], fill: "#ffff00" },
      { g: [{ rect: [20, 5, 60, 60], fill: "#ff0000" }], clipPath: "circle(30px at 30px 30px)" },
      { g: [{ rect: [60, 5, 60, 60], fill: "#0000ff" }], clipPath: "inset(15px 0 15px 0)" },
      { rect: [140, 5, 40, 40], fill: "#00ff00" },
      { g: [{ rect: [140, 5, 40, 40], fill: "#000000" }], opacity: 0.5 },
      { g: [{ rect: [0, 0, 20, 20], fill: "#ff00ff" }], transform: "translate(200 20)" },
      { g: [{ circle: [0, 0, 15], fill: "#808000", id: "in" }], transform: "translate(260 35)",
        clipPath: "inset(0 50% 0 0)" },
      { g: [
        { g: [{ rect: [0, 0, 10, 10], fill: "#ff0000" }], transform: "translate(5 5) scale(2)" },
      ], transform: "translate(300 10)" },
    ] } },
    { text: "groups", id: "groups" },
    { text: "views: " + n + " clicked=" + clicked + " grouped=" + grouped, color: "gray" },
  ] });
}

pf.on("start", draw);
pf.on("click", (e) => {
  if (e.id === "groups") grouped = !grouped;
  else clicked = e.id;
  draw();
});
pf.every(1, () => { n++; draw(); });
