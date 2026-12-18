// The test plugin of plugin-editor-typing.ps1 (PecoFence 0.5.7): a one-line box "q" as the
// first row, so that it stays where it is, and under it what the plugin got. As the plugins
// people write, it shows its view again at every `input` and by a timer every second.
let n = 0, inputs = 0, q = "";

function draw() {
  pf.show({ rows: [
    { input: { type: "line", id: "q", value: q, placeholder: "type here" } },
    { text: "got: n=" + n + " inputs=" + inputs + " q=" + q + " end", color: "gray" },
  ] });
}

pf.on("start", draw);
pf.on("input", (e) => { inputs++; q = e.value; draw(); });
pf.on("text", (e) => { q = e.text; draw(); });
pf.every(1, () => { n++; draw(); });
