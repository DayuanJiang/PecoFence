// The test plugin of plugin-events.ps1 (PecoFence 0.5.7) for pieces of text that take a click
// and for text styles. A top-level row with such a piece or with a style is a container of
// itself, so it is two rows of the fence. The rows of the fence, as the steps name them:
//   1  "Read the manual or ask": piece 1 opens a declared address, piece 2 is a click ("ask")
//   3  a sentence whose piece "wrap" stands on two lines
//   5  a piece with an address whose host is not declared
//   6  "twin text" as it is; 8 italic; 10 underlined; 12 struck through
//   14 a bold piece in a larger size and a red piece with both lines
//   15 what the plugin got last
// A timer shows the view again every second with a count that grew.
let last = "-", asked = 0, wrap = 0, n = 0;

function draw() {
  pf.show({ rows: [
    { spans: [{ text: "Read " }, { text: "the manual", href: "https://example.com/manual" },
      { text: " or ask", id: "ask" }] },
    { spans: [{ text: "A piece of this sentence " },
      { text: "is long enough to go on to the next line and takes the click on both", id: "wrap" }] },
    { spans: [{ text: "Not declared: " }, { text: "elsewhere", href: "https://elsewhere.example.org/" }] },
    { text: "twin text", id: "t0" },
    { text: "twin text", id: "t1", style: { fontStyle: "italic" } },
    { text: "twin text", id: "t2", style: { textDecoration: "underline" } },
    { text: "twin text", id: "t3", style: { textDecoration: "line-through" } },
    { id: "t4", spans: [{ text: "twin ", style: { fontWeight: "bold", fontSize: "1.5em" } },
      { text: "text", style: { color: "#ff0000", textDecoration: "underline line-through" } }] },
    { text: "event: " + last + " | asked=" + asked + " wrap=" + wrap + " n=" + n, color: "gray" },
  ] });
}

pf.on("start", draw);
pf.on("click", (e) => {
  if (e.id === "ask") asked++;
  if (e.id === "wrap") wrap++;
  last = "click " + e.id;
  draw();
});
pf.every(1, () => { n++; draw(); });
