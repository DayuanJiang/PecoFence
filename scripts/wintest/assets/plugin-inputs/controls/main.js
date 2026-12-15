// The test plugin of plugin-inputs.ps1 (PecoFence 0.5.7) for HTML's inputs. Its rows, as the
// steps name them:
//   0 a check box        1 a slider from 0 to 100 in steps of 5
//   2, 3 two radio buttons of the name "unit"
//   4 a number box from 5 to 120 in steps of 5        5 a colour
//   6 what the plugin got last, its state, the views shown (n) and the events heard (ev)
// A timer shows the view again every second.
let s = { wifi: false, vol: "40", unit: "c", num: "25", ink: "#0078d4" }, last = "-", n = 0, ev = 0;

function draw() {
  pf.show({ rows: [
    { input: { type: "checkbox", id: "wifi", checked: s.wifi }, text: "Wi-Fi" },
    { input: { type: "range", id: "vol", min: 0, max: 100, step: 5, value: s.vol } },
    { input: { type: "radio", name: "unit", value: "c", checked: s.unit === "c" }, text: "Celsius" },
    { input: { type: "radio", name: "unit", value: "f", checked: s.unit === "f" }, text: "Fahrenheit" },
    { input: { type: "number", id: "num", value: s.num, min: 5, max: 120, step: 5 } },
    { input: { type: "color", id: "ink", value: s.ink }, text: "Ink" },
    { text: "event: " + last + " | " + [s.wifi, s.vol, s.unit, s.num, s.ink].join(" ") + " n=" + n + " ev=" + ev,
      color: "gray" },
  ] });
}

pf.on("start", draw);
pf.on("change", (e) => {
  ev++;
  if (e.id === "wifi") s.wifi = e.checked;
  if (e.id === "vol") s.vol = e.value;
  if (e.name === "unit") s.unit = e.value;
  if (e.id === "ink") s.ink = e.value;
  last = "change " + (e.id || e.name) + " " + (e.checked ?? e.value) +
    (e.valueAsNumber === undefined ? "" : " as " + e.valueAsNumber);
  draw();
});
pf.on("input", (e) => {
  ev++;
  if (e.id === "vol") s.vol = e.value;
  last = "input " + e.id + " " + e.value + (e.valid === undefined ? "" : " valid=" + e.valid);
  draw();
});
pf.on("text", (e) => {
  ev++;
  s.num = e.value;
  last = "text " + e.id + " [" + e.value + "] as " + e.valueAsNumber + " valid=" + e.valid;
  draw();
});
pf.every(1, () => { n++; draw(); });
