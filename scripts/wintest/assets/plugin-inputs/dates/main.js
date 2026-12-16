// The third test plugin of plugin-inputs.ps1 (PecoFence 0.5.7), for HTML's date and time. Its
// rows, as the steps name them:
//   0 a date, 2026-12-24, from 2026-12-01 to 2026-12-31        1 a time, 09:30
//   2 what the plugin got last, its state, the views shown (n) and the events heard (ev)
// A timer shows the view again every second.
let s = { due: "2026-12-24", at: "09:30" }, last = "-", n = 0, ev = 0;

function draw() {
  pf.show({ rows: [
    { input: { type: "date", id: "due", value: s.due, min: "2026-12-01", max: "2026-12-31", placeholder: "no date" } },
    { input: { type: "time", id: "at", value: s.at } },
    { text: "event: " + last + " | due=[" + s.due + "] at=" + s.at + " n=" + n + " ev=" + ev, color: "gray" },
  ] });
}

pf.on("start", draw);
pf.on("change", (e) => {
  ev++;
  if (e.id === "due") s.due = e.value;
  if (e.id === "at") s.at = e.value;
  last = "change " + e.id + " [" + e.value + "]";
  draw();
});
pf.every(1, () => { n++; draw(); });
