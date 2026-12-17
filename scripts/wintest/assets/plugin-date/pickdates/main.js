// The test plugin of plugin-date.ps1 (PecoFence 0.5.7): HTML's date and time inputs, which open
// PecoFence's flyouts. Its rows, as the steps name them:
//   0 what the plugin got last, its state, the views shown (n) and the events heard (ev)
//   1 a date "due", 2026-12-24                 2 a date "free" without a value
//   3 a date "ranged", 2026-12-15, from 2026-12-10 to 2027-01-05
//   4 a time "at", 09:30
//   5 a region that scrolls, with 6 a text and 7 a date "inner", 2026-12-24, in it
//   8 a one-line box "note"
//   9 buttons that change the date "due" three seconds after their click (a flyout is open by
//     then): "Drop" takes it out of the view, "Move" puts it under the box "note", "Retype"
//     makes a one-line box of it, "Unname" puts a date without an id in its place, "Supply"
//     gives it the value 2026-12-30; "Back" undoes them
// A timer shows the view again every second.
let s = { due: "2026-12-24", free: "", ranged: "2026-12-15", inner: "2026-12-24", at: "09:30" };
let last = "-", n = 0, ev = 0, mode = "", note = "";

function draw() {
  const due = mode === "retype" ? { input: { type: "line", id: "due", value: s.due } }
    : mode === "unname" ? { input: { type: "date", value: s.due } }
    : { input: { type: "date", id: "due", value: s.due, placeholder: "no date" } };
  pf.show({ rows: [
    { text: "event: " + last + " | due=[" + s.due + "] free=[" + s.free + "] ranged=[" + s.ranged + "] inner=[" + s.inner + "] at=" + s.at + " note=" + note + " mode=" + mode + " n=" + n + " ev=" + ev, color: "gray" },
    mode === "drop" || mode === "move" ? { text: "(no due here)" } : due,
    { input: { type: "date", id: "free", value: s.free, placeholder: "no date" } },
    { input: { type: "date", id: "ranged", value: s.ranged, min: "2026-12-10", max: "2027-01-05" } },
    { input: { type: "time", id: "at", value: s.at } },
    { id: "pane", style: { height: 44, overflowY: "auto", flexDirection: "column", gap: 4 }, children: [
      { text: "in a region that scrolls" },
      { input: { type: "date", id: "inner", value: s.inner } },
    ] },
    { input: { type: "line", id: "note", value: note, placeholder: "a note" } },
    { cells: ["Drop", "Move", "Retype", "Unname", "Supply", "Back"].map((t) => ({ text: t, id: t.toLowerCase() })) },
    ...(mode === "move" ? [due] : []),
  ] });
}

pf.on("start", draw);
pf.on("change", (e) => {
  ev++;
  if (e.id in s) s[e.id] = e.value;
  last = "change " + e.id + " [" + e.value + "]" + (e.text === e.value ? "" : " (text differs)");
  draw();
});
pf.on("text", (e) => { ev++; if (e.id === "note") note = e.text; last = "text " + e.id + " [" + e.text + "]"; draw(); });
pf.on("click", (e) => {
  if (e.id === "back") mode = "";
  else if (e.id === "supply") pf.after(3, () => { s.due = "2026-12-30"; last = "supplied"; draw(); });
  else pf.after(3, () => { mode = e.id; last = "mode " + e.id; draw(); });
  last = "click " + e.id;
  draw();
});
pf.every(1, () => { n++; draw(); });
