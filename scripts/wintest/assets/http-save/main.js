// The test plugin of tests/plugin-http-save.ps1: each pf.http.save it tries is a row
// "<what>: status=<n> body=<body>" or "<what>: refused: <why>"; the last row shows pic.png.
const BASE = "http://127.0.0.1:18731";
const rows = {};
let picture;
const show = () => pf.show({
  rows: [...Object.entries(rows).map(([k, text]) => ({ text: k + ": " + text, size: "small" })),
         ...(picture ? [{ image: picture, height: 96 }] : [])],
});
async function tried(what, call) {
  try {
    const a = await call();
    rows[what] = "status=" + a.status + " body=" + JSON.stringify(a.body.length > 40 ? "length " + a.body.length : a.body);
  } catch (e) {
    rows[what] = "refused: " + e.message;
  }
  show();
}
pf.on("start", async () => {
  if (!pf.http.save) {
    rows.none = "no pf.http.save";
    return show();
  }
  await tried("png", () => pf.http.save(BASE + "/pic.png", "pic.png", { headers: { "X-Test": "1" } }));
  await tried("jpg", () => pf.http.save(BASE + "/pic.jpg", "pic.jpg"));
  await tried("moved", () => pf.http.save(BASE + "/moved", "moved.png"));
  await tried("away", () => pf.http.save(BASE + "/away", "away.png"));
  await tried("page", () => pf.http.save(BASE + "/page", "page.png"));
  await tried("missing", () => pf.http.save(BASE + "/missing", "missing.png"));
  await tried("big", () => pf.http.save(BASE + "/big", "big.png"));
  await tried("name", () => pf.http.save(BASE + "/pic.png", "../up.png"));
  await tried("host", () => pf.http.save("https://example.org/pic.png", "host.png"));
  // pf.http.get's options cannot make it a save.
  await tried("get", () => pf.http.get(BASE + "/pic.png", { save: "get.png" }));
  rows.files = (await pf.data.list()).join(",");
  picture = "pic.png";
  rows.done = "yes";
  show();
});
