// The page of the test plugin pd-web. The first part is the example of docs/PLUGIN-DATA.md as it stands there.
const picture = pf.fence.id + "-cover.png";

pf.on("settingsAction", async ({ key }) => {
  if (key === "showPicture") {
    await pf.data.reveal(picture);
  } else if (key === "importPicture") {
    // Windows' dialog. The folder of the file becomes one the plugin may read.
    const path = await pf.folder.pickFile(["png"]);
    if (!path) return;
    const file = await fetch(await pf.folder.url(path));
    const bytes = new Uint8Array(await file.arrayBuffer());
    let text = "";
    for (let i = 0; i < bytes.length; i += 32768) text += String.fromCharCode(...bytes.subarray(i, i + 32768));
    await pf.data.writeBytes(picture, btoa(text));
  }
});

// For the steps: what happened goes into a data file, one line each.
const lines = [];
const say = async (text) => { lines.push(text); document.getElementById("said").textContent = text; await pf.data.write(pf.fence.id + "-log.txt", lines.join("\n")); };
const told = (what, promise) => promise.then(() => say(what + " shown"), (e) => say(what + " refused: " + e.message));
pf.on("settingsAction", ({ key }) => say("event " + key));
document.getElementById("own").onclick = () => told("own", pf.data.reveal(picture));
document.getElementById("doc").onclick = () => told("doc", pf.folder.reveal("C:\\pf\\run\\proj\\report.docx"));
document.getElementById("other").onclick = () => told("other", pf.folder.reveal("C:\\Windows\\win.ini"));
document.getElementById("late").onclick = () => setTimeout(() => told("late", pf.data.reveal(picture)), 1500);
document.getElementById("twice").onclick = () => { told("first", pf.data.reveal(picture)); told("second", pf.data.reveal(picture)); };
say("ready");
