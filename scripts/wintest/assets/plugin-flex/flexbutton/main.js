// The test plugin of plugin-flex.ps1 for a button with a glyph and words in a grid (PecoFence
// 0.5.7). The rows of the fence, as the steps name them:
//   1, 3, 5, 7, 9, 11 six buttons at top level, each a glyph and words (a top-level row with a
//     style is a container of that one row: 0, 2, ...)
//   12 a grid; in it six rows (13, 16, 19, 22, 25, 28), each a text (14, 17, ...) and at its
//     right end the same button as at top level (15, 18, 21, 24, 27, 30)
//   31 what the plugin shows
"use strict";
const LABELS = ["Open Task Manager", "Open", "Open the folder", "Copy address", "Refresh now", "Settings and more"];
const button = (n) => ({ input: { type: "button", id: "b" + n, value: "\uE8A7 " + LABELS[n] }, style: { backgroundColor: "transparent" } });
const line = (n) => ({ style: { flexDirection: "row", justifyContent: "space-between", alignItems: "center" },
  children: [{ text: "IP address 192.168.1." + (20 + n) }, button(n)] });
pf.on("start", () => pf.show({ rows: [
  ...LABELS.map((_, n) => button(n)),
  { style: { display: "grid", gridTemplateColumns: "1fr", rowGap: 6 }, children: LABELS.map((_, n) => line(n)) },
  { text: "event: buttons", color: "gray" },
] }));
