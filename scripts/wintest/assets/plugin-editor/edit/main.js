// The test plugin of plugin-editor-keys.ps1: the three kinds of box a fence types in itself.
// Row 0 says what the plugin heard last and how many events of each kind came (i input,
// t text, c change, s submit); texts are written as the code points of their characters, the
// last 80 characters of that. The rows, as the steps name them:
//   1 a one-line box "q"
//   2 a box of three lines "t"
//   3 a number box "n" from 0 to 3 in steps of 0.5
//   4 a date without an id (it opens Windows' picker: PecoFence's flyout needs the id)
//   5 a container that holds 6 a one-line box "x" and 7 a button "clear" in the box's corner
//   8 a button "Reset": everything back to the start
// Two texts typed into "q" change the view while the box is open: "mm" puts a row above the
// boxes (the box's row moves down), "zz" takes the box "q" out of the view.
let last = "-", q = "", t = "", n = "1", x = "", above = 0, gone = false;
let count = { input: 0, text: 0, change: 0, submit: 0 };
const hex = (s) => Array.from(s).map((ch) => ch.codePointAt(0).toString(16)).join(",");
const tail = (s) => (s.length > 80 ? "..." + s.slice(-80) : s);

function draw() {
  const rows = [{ text: "event: " + last + " | i=" + count.input + " t=" + count.text + " c=" + count.change + " s=" + count.submit + " end", color: "gray" }];
  for (let i = 0; i < above; i++) rows.push({ text: "a row above the boxes" });
  if (!gone) rows.push({ input: { type: "line", id: "q", value: q, placeholder: "one line" } });
  rows.push({ input: { type: "text", id: "t", lines: 3, value: t, placeholder: "three lines" } });
  rows.push({ input: { type: "number", id: "n", value: n, min: 0, max: 3, step: 0.5, placeholder: "a number" } });
  rows.push({ input: { type: "date", value: "2026-12-18" } });
  rows.push({ style: { flexDirection: "column" }, children: [
    { input: { type: "line", id: "x", value: x, placeholder: "a button in its corner" }, style: { paddingRight: 28 } },
    { input: { type: "button", id: "clear", value: "x" }, style: { width: 20, height: 20, position: "absolute", top: 2, right: 4 } },
  ] });
  rows.push({ cells: [{ text: "Reset", id: "reset" }] });
  pf.show({ rows });
}
function keep(id, value) {
  if (id === "q") q = value;
  if (id === "t") t = value;
  if (id === "n") n = value;
  if (id === "x") x = value;
}

pf.on("start", draw);
pf.on("input", (e) => {
  count.input++;
  keep(e.id, e.value);
  if (e.id === "q" && e.value === "mm") above = 1;
  if (e.id === "q" && e.value === "zz") gone = true;
  last = "input " + e.id + "=" + tail(hex(e.value));
  draw();
});
pf.on("text", (e) => {
  count.text++;
  keep(e.id, e.text);
  last = "text " + e.id + "=" + tail(hex(e.text)) + (e.valueAsNumber === undefined ? "" : " as " + e.valueAsNumber + " valid=" + e.valid);
  draw();
});
pf.on("change", (e) => {
  count.change++;
  keep(e.id, e.text);
  last = "change " + e.id + "=" + tail(hex(e.text));
  draw();
});
pf.on("submit", (e) => {
  count.submit++;
  last += " then submit " + e.id;
  draw();
});
pf.on("click", (e) => {
  if (e.id === "reset") {
    q = ""; t = ""; n = "1"; x = ""; above = 0; gone = false;
    count = { input: 0, text: 0, change: 0, submit: 0 };
  }
  if (e.id === "clear") x = "";
  last = "click " + e.id;
  draw();
});
