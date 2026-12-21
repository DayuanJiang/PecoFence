// Probe for a light plugin that is a tab of a group (tests/tool-tabs.ps1). Its one row says what it
// was told and what ran: how often show and hide came, how many of its one-second timers ran, how
// many resize events came, the size it knows and the theme it knows. The row is shown anew at each
// of them.
let shows = 0, hides = 0, ticks = 0, resizes = 0;
function draw() {
  pf.show({ rows: [{ text: "probe shows " + shows + " hides " + hides + " ticks " + ticks + " resizes " + resizes + " size " + pf.fence.width + " x " + pf.fence.height + " theme " + pf.theme }] });
}
pf.on("start", draw);
pf.on("show", () => { shows += 1; draw(); });
pf.on("hide", () => { hides += 1; draw(); });
pf.on("resize", () => { resizes += 1; draw(); });
pf.on("theme", draw);
pf.every(1, () => { ticks += 1; draw(); });
