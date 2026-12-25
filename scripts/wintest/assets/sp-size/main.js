// Probe: the size the fence told its plugin. No timer: a view is shown at the start and at each
// `resize` only, so the text says what the plugin knew when it last heard of a size.
let events = 0;
function draw() { pf.show({ rows: [{ text: "size " + pf.fence.width + " x " + pf.fence.height + ", resize events " + events }] }); }
pf.on("start", draw);
pf.on("resize", () => { events += 1; draw(); });
