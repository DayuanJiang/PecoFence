// The test plugin of plugin-inputs.ps1 (PecoFence 0.5.7): the inputs of a light plugin's view.
// Row 0 says what the plugin got last. The rows, as the steps name them:
//   1 a drop-down "to": English, 日本語 (chosen), Deutsch (cannot be chosen), Français
//   2 a card that holds 3 a text and 4 a drop-down "in": Alpha (chosen), Beta
// A timer shows the view again every second with a count that grew (a view that comes while a
// menu is open).
let last = "-", to = "ja", inside = "a", n = 0;

function draw() {
  pf.show({ rows: [
    { text: "event: " + last + " | to=" + to + " in=" + inside + " n=" + n, color: "gray" },
    { input: { type: "select", id: "to", value: to, options: [
      { value: "en", label: "English" }, { value: "ja", label: "日本語" },
      { value: "de", label: "Deutsch", disabled: true }, { value: "fr", label: "Français" },
    ] } },
    { style: { gap: 8, padding: 6, alignItems: "center", border: "1px solid ButtonBorder", borderRadius: 6 }, children: [
      { text: "In a card" },
      { input: { type: "select", id: "in", value: inside, options: [{ value: "a", label: "Alpha" }, { value: "b", label: "Beta" }] }, style: { flex: 1 } },
    ] },
  ] });
}

pf.on("start", draw);
pf.on("change", (e) => {
  if (e.id === "to") to = e.value;
  if (e.id === "in") inside = e.value;
  last = "change " + e.id + "=" + e.value;
  draw();
});
pf.every(1, () => { n++; draw(); });
