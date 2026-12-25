// The test plugin of plugin-input-ime.ps1 (PecoFence 0.5.7): a box's text typed through an
// input method. Row 0 says what the plugin got: the last event, the count of new views (n), the
// count of input events, the order of the input (i) and text (t) events, and what it holds of
// each box. Texts are written as the code points of their characters (4f60,597d for 你好), so
// the steps read them whatever the box's code page. The rows, as the steps name them:
//   1 a one-line box "q" at top level
//   2 a card that holds 3 a text and 4 a one-line box "c"
//   5 a button "Reset": everything back to the start
// A timer shows the view again every second with a count that grew (a view that comes while a
// word is being composed).
let last = "-", n = 0, inputs = 0, seq = "", q = "", c = "";
const hex = (s) => Array.from(s).map((ch) => ch.codePointAt(0).toString(16)).join(",");

function draw() {
  pf.show({ rows: [
    { text: "event: " + last + " | n=" + n + " inputs=" + inputs + " seq=" + seq + " q=" + hex(q) + " c=" + hex(c) + " end", color: "gray" },
    { input: { type: "line", id: "q", value: q, placeholder: "type here" } },
    { style: { gap: 8, padding: 6, alignItems: "center", border: "1px solid ButtonBorder", borderRadius: 6 }, children: [
      { text: "In a card" },
      { input: { type: "line", id: "c", value: c, placeholder: "in the card" }, style: { flex: 1 } },
    ] },
    { cells: [{ text: "Reset", id: "reset" }] },
  ] });
}

pf.on("start", draw);
pf.on("input", (e) => {
  inputs++; seq += "i";
  if (e.id === "q") q = e.value;
  if (e.id === "c") c = e.value;
  last = "input " + e.id + "=" + hex(e.value);
  draw();
});
pf.on("text", (e) => {
  seq += "t";
  if (e.id === "q") q = e.text;
  if (e.id === "c") c = e.text;
  last = "text " + e.id + "=" + hex(e.text);
  draw();
});
pf.on("click", (e) => {
  if (e.id === "reset") { inputs = 0; seq = ""; q = ""; c = ""; }
  last = "click " + e.id;
  draw();
});
pf.every(1, () => { n++; draw(); });
