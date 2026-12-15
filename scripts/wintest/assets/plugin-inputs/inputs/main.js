// The test plugin of plugin-inputs.ps1 (PecoFence 0.5.7): the inputs of a light plugin's view.
// Row 0 says what the plugin got last. The rows, as the steps name them:
//   1 a drop-down "to": English, 日本語 (chosen), Deutsch (cannot be chosen), Français
//   2 a card that holds 3 a text and 4 a drop-down "in": Alpha (chosen), Beta
//   5 a one-line box "q": the plugin hears it while the user types (30 ms for every input)
//   6 a box of two lines "memo", heard while the user types too
//   7 three buttons: "Add" brings a box "new" with autofocus (row 8), "Later" brings a box "late"
//     with autofocus two seconds later, from a timer (row 8 or 9), "Reset" takes both away
// A timer shows the view again every second with a count that grew (a view that comes while a
// menu is open).
let last = "-", to = "ja", inside = "a", n = 0, q = "", memo = "", inputs = 0, adding = false, late = false;
const burn = (ms) => { const t = Date.now(); while (Date.now() - t < ms) {} };

function draw() {
  pf.show({ rows: [
    { text: "event: " + last + " | to=" + to + " in=" + inside + " n=" + n + " inputs=" + inputs + " memo=" + memo.split("\n").join("/") + " q=" + q, color: "gray" },
    { input: { type: "select", id: "to", value: to, options: [
      { value: "en", label: "English" }, { value: "ja", label: "日本語" },
      { value: "de", label: "Deutsch", disabled: true }, { value: "fr", label: "Français" },
    ] } },
    { style: { gap: 8, padding: 6, alignItems: "center", border: "1px solid ButtonBorder", borderRadius: 6 }, children: [
      { text: "In a card" },
      { input: { type: "select", id: "in", value: inside, options: [{ value: "a", label: "Alpha" }, { value: "b", label: "Beta" }] }, style: { flex: 1 } },
    ] },
    { input: { type: "line", id: "q", value: q, placeholder: "type to search" } },
    { input: { type: "text", id: "memo", lines: 2, value: memo, placeholder: "two lines" } },
    { cells: [{ text: "Add", id: "add" }, { text: "Later", id: "later" }, { text: "Reset", id: "reset" }] },
    ...(adding ? [{ input: { type: "line", id: "new", value: "", placeholder: "a new one", autofocus: true } }] : []),
    ...(late ? [{ input: { type: "line", id: "late", value: "", placeholder: "from a timer", autofocus: true } }] : []),
  ] });
}

pf.on("start", draw);
pf.on("change", (e) => {
  if (e.id === "to") to = e.value;
  if (e.id === "in") inside = e.value;
  last = "change " + e.id + "=" + e.value;
  draw();
});
pf.on("input", (e) => { burn(30); inputs++; if (e.id === "q") q = e.value; if (e.id === "memo") memo = e.value; last = "input " + e.id; draw(); });
pf.on("change", (e) => { if (e.id === "memo") { memo = e.text; last = "change memo"; draw(); } });
pf.on("submit", (e) => { last = "submit " + e.id; draw(); });
pf.on("text", (e) => { if (e.id === "q") q = e.text; last = "text " + e.id + (e.value === e.text ? "" : " (value differs)"); draw(); });
pf.on("click", (e) => {
  if (e.id === "add") adding = true;
  if (e.id === "later") pf.after(2, () => { late = true; last = "timer"; draw(); });
  if (e.id === "reset") { adding = false; late = false; }
  last = "click " + e.id;
  draw();
});
pf.every(1, () => { n++; draw(); });
