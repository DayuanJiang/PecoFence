// The local light plugin of tests\plugin-local-light.ps1: one row with a word the steps change.
const word = "one";
pf.on("start", () => {
  console.log("started with", { word });
  pf.show({ rows: [{ text: "local light " + word }] });
});
