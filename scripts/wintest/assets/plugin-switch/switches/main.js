// The test plugin of plugin-switch.ps1 (PecoFence 0.5.7): HTML's check box with `switch`.
// Its rows, as the steps name them:
//   0 a switch        1 a switch that is on and disabled
//   2 what the plugin got last, its state, the views shown (n) and the events heard (ev)
let s = { bt: false }, last = "-", n = 0, ev = 0;

function draw() {
  n++;
  pf.show({ rows: [
    { input: { type: "checkbox", switch: true, id: "bt", checked: s.bt }, text: "Bluetooth" },
    { input: { type: "checkbox", switch: true, id: "lock", checked: true, disabled: true }, text: "Locked" },
    { text: "event: " + last + " | " + s.bt + " n=" + n + " ev=" + ev, color: "gray" },
  ] });
}

pf.on("start", draw);
pf.on("change", (e) => {
  ev++;
  if (e.id === "bt") s.bt = e.checked;
  last = "change " + e.id + " " + e.checked;
  draw();
});
