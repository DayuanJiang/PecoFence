// The second test plugin of plugin-canvas.ps1 (PecoFence 0.5.7): charts by Chart.js's
// configuration.
//   The first chart, 100 tall: four bars of 25, 50, 100 and 75 on an axis that ends at 100, in
//   red, green, blue and magenta, without axes and legend, so the bars are 24, 48, 96 and 72
//   tall (two pixels stay free over and under the plot).
//   The second, 120 tall: a line of 10, 30 and 20 in red, filled in green down to the axis,
//   with its axes and its legend "Load".
//   The third, 100 tall: two datasets stacked on an axis that ends at 100, cyan (25 and 50)
//   under yellow (50 and 25), without axes and legend: the yellow bars stand on the cyan ones.
// options.animation is a key PecoFence does not read: the log names it.
let n = 0;

function draw() {
  pf.show({ rows: [
    { chart: { type: "bar",
        data: { labels: ["Mon", "Tue", "Wed", "Thu"],
          datasets: [{ data: [25, 50, 100, 75], backgroundColor: ["#ff0000", "#00ff00", "#0000ff", "#ff00ff"] }] },
        options: { scales: { x: { display: false }, y: { display: false, max: 100 } },
          plugins: { legend: { display: false } }, animation: false } },
      style: { height: 100 } },
    { chart: { type: "line",
        data: { labels: ["a", "b", "c"],
          datasets: [{ label: "Load", data: [10, 30, 20], borderColor: "#ff0000", backgroundColor: "#00ff00", fill: true }] } },
      style: { height: 120 } },
    { chart: { type: "bar",
        data: { labels: ["A", "B"],
          datasets: [{ data: [25, 50], backgroundColor: "#00ffff" }, { data: [50, 25], backgroundColor: "#ffff00" }] },
        options: { scales: { x: { display: false, stacked: true }, y: { display: false, stacked: true, max: 100 } },
          plugins: { legend: { display: false } } } },
      style: { height: 100 } },
    { text: "views: " + n, color: "gray" },
  ] });
}

pf.on("start", draw);
pf.every(2, () => { n++; draw(); });
