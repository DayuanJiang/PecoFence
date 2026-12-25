// The test plugin of plugin-keys.ps1 (PecoFence 0.5.7): the DOM's keydown. Its rows:
//   0 a row with an id (a click on it gives the fence the keyboard)
//   1 a one-line box
//   2 the last four keys it heard (C+ and S+ before a key pressed with Ctrl or Shift, * after
//     one that repeats, Space for " "), how many it heard, the box's text, the views shown (n)
// A timer shows the view again every second.
let log = [], keys = 0, box = "", n = 0;

function draw() {
  pf.show({ rows: [
    { text: "Click here, then press keys", id: "row" },
    { input: { type: "line", id: "box", value: box, placeholder: "a box" } },
    { text: "event: " + log.slice(-4).join(" ") + " | keys=" + keys + " box=" + box + " n=" + n, color: "gray" },
  ] });
}

pf.on("keydown", (e) => {
  keys++;
  log.push((e.ctrlKey ? "C+" : "") + (e.shiftKey ? "S+" : "") + (e.key === " " ? "Space" : e.key) + (e.repeat ? "*" : ""));
  draw();
});
pf.on("text", (e) => { box = e.value; draw(); });
pf.on("start", draw);
pf.every(1, () => { n++; draw(); });
