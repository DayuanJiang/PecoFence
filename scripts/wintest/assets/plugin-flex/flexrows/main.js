// The test plugins of plugin-flex-rows.ps1: the same rows twice. In "flexrows" they are top-level
// rows; in "flexrows-boxed" (the same file with BOXED true) they are the rows of one column
// container (rows of cells among them, PecoFence 0.5.7 with its second part of the light view).
// In a container the gap is the only distance and a row's box is its content's, so the boxed
// variant says the distances of top-level rows in CSS (apart, below):
//   two rows of text, or of cells without one of HTML's inputs, stand 6 apart (a top-level row
//   has 3 over and 3 under its text);
//   two rows of which one is a control (a box, a to-do) stand 8 apart (control_look.rs:
//   SPACING_DEFAULT);
//   a to-do row is as tall as a control, 32 (TEXT_CONTROL_THEME_MIN_HEIGHT), with its line in
//   the middle, and two of them touch.
// A row of cells takes no style: it stands in a container of its own, as a to-do does for its
// height. A plain row stands first in both, and a box is the first of the rows: the container
// is a control and stands 8 under the plain row, as the box does at top level.
const BOXED = false;
const rows = [
  { input: { type: "line", id: "line", value: "", placeholder: "A one-line box" } },
  { text: "plain text" },
  { text: "bold text", bold: true },
  { text: "large text", size: "large" },
  { text: "small red text", size: "small", color: "red" },
  { text: "with an emoji", icon: "☀️" },
  { text: "a Fluent icon and a tip", icon: "\uE768", tip: "tip", id: "icon" },
  { text: "一行比较长的中文，会在窄的栅栏里折成两行或者三行，后面跟着 English words and 12345", color: "#1e90ff" },
  { input: { type: "line", id: "line2", value: "typed text in the box" } },
  { input: { type: "text", id: "text", lines: 3, value: "first line\nsecond line\nthird line\nfourth line", placeholder: "A box of three lines" } },
  { text: "a to-do", todo: false, id: "t1" },
  { text: "a done to-do", todo: true, id: "t2" },
  { text: "Disk C: 62%", progress: 0.62 },
  { spans: [{ text: "CPU " }, { text: "23%", color: "green", bold: true }, { text: " and " }, { text: "warm", color: "orange" }] },
  { text: "secret 1234", blur: true },
  { cells: [{ text: "Play", id: "play" }, { icon: "\uE768", id: "glyph" }, { text: "On", id: "on", checked: true }, { text: "Check", check: true, id: "chk" }, { text: "plain" }] },
  { cells: [{ text: "Vol" }, { slider: 0.4, id: "vol" }, { text: "40%", width: 40, align: "right" }] },
  { cells: [{ text: "A long text that fills the room and ends with an ellipsis", fill: true, id: "w" }, { text: "Top", id: "top" }, { text: "Under", under: true, id: "under" }] },
  { text: "the last row", id: "last" },
];
const todo = (r) => r.todo !== undefined;
const control = (r) => r.input !== undefined || todo(r);
// How far under the row before it a top-level row stands.
const apart = (before, r) => (todo(before) && todo(r) ? 0 : control(before) || control(r) ? 8 : 6);
function boxed() {
  return rows.map((r, i) => {
    const style = { marginTop: i === 0 ? 0 : apart(rows[i - 1], r) };
    if (todo(r)) return { style: { ...style, height: 32, flexDirection: "column", justifyContent: "center" }, children: [r] };
    if (r.cells) return { style: { ...style, flexDirection: "column" }, children: [r] };
    return { ...r, style };
  });
}
pf.on("start", () => {
  const first = { text: "the same rows at top level and in a container", color: "gray" };
  pf.show({ rows: BOXED ? [first, { style: { flexDirection: "column" }, children: boxed() }] : [first, ...rows] });
});
