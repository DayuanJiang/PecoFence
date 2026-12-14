// flexdemo's main.js in a plugin that declares PecoFence 0.5.0: its view is not shown.
// The test plugin of plugin-flex.ps1: containers of a light plugin's view (PecoFence 0.5.8).
// Row 0 says what the plugin got last, whether the pointer is on the card (hover) and what
// the box holds. The rows in document order, as the steps name them:
//   1 a column container                       6 a plain text of the card
//   2 the card (id "card", a tip, a menu,      7 a line of two: 8 "left" and 9 "right"
//     hover: "event")                          10 a container that is refused (a row of cells
//   3 a text with only a tip                      inside it): one line that says why
//   4 a button: a text with an id and its own
//     background, radius and padding
//   5 a one-line box
// A click on "left" takes the box out of the view three seconds later (and "right" puts it back).
let last = "-";
let hover = "-";
let box = "";
let withBox = true;

function draw() {
  const card = {
    id: "card", tip: "the card's tip", hover: "event", menu: [{ id: "entry", title: "The card's entry" }],
    style: { flexDirection: "column", gap: 4, padding: 8, borderRadius: 8, border: "1px solid ButtonBorder", backgroundColor: "ButtonFace" },
    children: [
      { text: "a text with only a tip", tip: "the text's tip" },
      { text: "A button", id: "own", style: { alignSelf: "flex-start", padding: "2px 10px", borderRadius: 6, border: "1px solid ButtonBorder", backgroundColor: "ButtonFace" } },
      ...(withBox ? [{ input: { type: "line", id: "box", value: box, placeholder: "A box in the card" } }] : [{ text: "(the box is gone)", color: "gray" }]),
      { text: "a plain text of the card, which is long enough to wrap in a narrow fence" },
    ],
  };
  pf.show({ rows: [
    { text: "event: " + last + " | hover: " + hover + " | box=" + box, color: "gray" },
    { style: { flexDirection: "column", gap: 6 }, children: [
      card,
      { style: { gap: 8 }, children: [
        { text: "left", id: "left", style: { flex: 1, textAlign: "center" } },
        { text: "right", id: "right", style: { flex: 1, textAlign: "center" } },
      ] },
    ] },
    { children: [{ cells: [{ id: "b", text: "a row of cells" }] }] },
  ] });
}

pf.on("start", draw);
pf.on("click", (e) => {
  last = "click " + e.id;
  if (e.id === "left") pf.after(3, () => { withBox = false; last = "box gone"; draw(); });
  if (e.id === "right") withBox = true;
  draw();
});
pf.on("dblclick", (e) => { last = "dblclick " + e.id; draw(); });
pf.on("command", (e) => { last = "command " + e.id + " via " + e.via + " row " + e.row; draw(); });
pf.on("enter", (e) => { hover = "enter " + e.row; draw(); });
pf.on("leave", () => { hover = "leave"; draw(); });
pf.on("text", (e) => { box = e.text; last = "text " + e.id; draw(); });
