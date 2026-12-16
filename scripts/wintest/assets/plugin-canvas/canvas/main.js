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
// The second canvas has 200 paths, which move a little every second.
// The third canvas has SVG's groups (the steps find its top left by the yellow square there):
//   a magenta square that its group moves to (40, 20), 20 wide;
//   a red square, 10 wide, in a group in that group: it stands at (100, 30), twice as large;
//   a circle "in" of radius 15 that its group moves to (200, 35).
let n = 0, clicked = "-";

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
    { canvas: { height: 60, draw: wedges } },
    { canvas: { height: 70, draw: [
      { rect: [0, 0, 6, 6], fill: "#ffff00" },
      { g: [
        { rect: [0, 0, 20, 20], fill: "#ff00ff" },
        { g: [{ rect: [0, 0, 10, 10], fill: "#ff0000" }], transform: "translate(60 10) scale(2)" },
      ], transform: "translate(40 20)" },
      { g: [{ circle: [0, 0, 15], fill: "#808000", id: "in" }], transform: "translate(200 35)" },
    ] } },
    { text: "views: " + n + " clicked=" + clicked, color: "gray" },
  ] });
}

pf.on("start", draw);
pf.on("click", (e) => { clicked = e.id; draw(); });
pf.every(1, () => { n++; draw(); });
