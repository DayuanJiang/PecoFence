// The test plugins of plugin-flex-rows.ps1: the same rows twice. In "flexrows" they are top-level
// rows; in "flexrows-boxed" (the same file with BOXED true) they are the rows of one column
// container (rows of cells among them, PecoFence 0.5.7 with its second part of the light view).
// A plain row stands first in both: a container that is the
// first row starts one DIP lower, at the content's top edge.
const BOXED = false;
const rows = [
  { text: "plain text" },
  { text: "bold text", bold: true },
  { text: "large text", size: "large" },
  { text: "small red text", size: "small", color: "red" },
  { text: "with an emoji", icon: "☀️" },
  { text: "a Fluent icon and a tip", icon: "\uE768", tip: "tip", id: "icon" },
  { text: "一行比较长的中文，会在窄的栅栏里折成两行或者三行，后面跟着 English words and 12345", color: "#1e90ff" },
  { input: { type: "line", id: "line", value: "", placeholder: "A one-line box" } },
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
pf.on("start", () => {
  const first = { text: "the same rows at top level and in a container", color: "gray" };
  pf.show({ rows: BOXED ? [first, { style: { flexDirection: "column" }, children: rows }] : [first, ...rows] });
});
