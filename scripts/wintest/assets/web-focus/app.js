// Tells the steps what it has in the data file state.txt: the text of the box, the Esc keys it
// saw, which app.js and main.js run, and when the page began. A "q" in the box: the page has its
// own use for Esc.
"use strict";
const MARK = "app-1";
const box = document.getElementById("box");
const s = { text: "", esc: 0, app: MARK, main: "", began: Date.now() };
let last = "";
function tell() {
  s.text = box.value;
  const now = JSON.stringify(s);
  if (now === last) return;
  last = now;
  document.getElementById("out").textContent = now;
  pf.data.write("state.txt", now);
}
addEventListener("keydown", e => {
  if (e.key !== "Escape") return;
  s.esc++;
  if (box.value.includes("q")) e.preventDefault();
  tell();
});
box.addEventListener("input", tell);
pf.on("message", m => {
  s.main = m.mark;
  if (m.focus) { box.value = ""; box.focus(); }
  tell();
});
pf.post("hello");
tell();
