// The light test plugin pd-light: a row that shows its file, and two buttons in the settings.
const file = pf.fence.id + "-dot.png";
let said = "ready";
const view = () => pf.show({ rows: [{ text: said, id: "show" }] });
const say = (text) => { said = text; view(); };
const show = () => {
  try { pf.data.reveal(file).then(() => say("shown"), (e) => say("failed: " + e.message)); } catch (e) { say("refused: " + e.message); }
};
pf.on("start", view);
pf.on("click", show);
pf.on("settingsAction", async ({ key }) => {
  if (key === "show") return show();
  // The first bytes of a PNG file, and back.
  await pf.data.writeBytes(file, "iVBORw0KGgo=");
  say("saved " + await pf.data.readBytes(file) + " " + JSON.stringify(pf.settings));
});
pf.after(2, () => { try { pf.data.reveal(file); } catch (e) { said = "timer: " + e.message; view(); } });
