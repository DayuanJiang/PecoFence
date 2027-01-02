# Pictures, File Explorer and buttons in a plugin's settings

What a plugin can do from PecoFence 0.6.0 on: keep the bytes of a file (a picture, say) with its
data, show a file in File Explorer, and have buttons in its settings. All of it is there for light
and for web plugins. A plugin that uses one of these says `"api": 3` and `"minPecoFence": "0.6.0"`,
so that an older PecoFence does not start it.

## Files

| Call | Needs | Answer |
|---|---|---|
| `pf.data.writeBytes(name, base64)` | a data name | `null`: the plugin's data file `name` holds the bytes |
| `pf.data.readBytes(name)` | a data name | the bytes in base64, or `null` when there is no such file |
| `pf.data.reveal(name)` | a data name, a click | `null`: File Explorer opens with the file selected |
| `pf.folder.reveal(path)` | `folders`, a path inside a folder the user picked for this fence, a click | the same for that file or folder |

The names and the space are those of `pf.data.read` and `write`: a file has at most 20 MB, all data
files of a plugin 200 MB, and they are deleted when the plugin is uninstalled.

- Base64 is the standard kind with padding, without `data:image/png;base64,` in front.
- One call carries at most 1 MB, about 750 KB of a file. Make a larger picture smaller first, for
  example with a canvas in the page. What the user drops on the fence is copied by
  `pf.drop.save` at any size up to 20 MB.
- A page reads a file of up to 20 MB. `main.js` gets at most what fits its 2 MB answer, about
  1.5 MB of a file.
- A click is one in the page less than a second ago, or in `main.js` the handler of a `click`,
  `dblclick`, `command`, `submit` or `settingsAction` before its first `await`. Each click shows one
  file. A call from `pecofence-cli` ([PLUGIN-METHODS.md](PLUGIN-METHODS.md)) is no click.
- `reveal` only shows the file. One that is open in its program is shown too.

## A button in the settings

A setting with the type `action` is a button. Each fence of the plugin has its own one in
Settings › 小工具 › the plugin.

```json
{
  "id": "picture-journal",
  "version": "1.0.0",
  "name": { "en": "Picture journal" },
  "description": { "en": "Keep a picture in each fence." },
  "author": "Example",
  "layer": "web",
  "api": 3,
  "minPecoFence": "0.6.0",
  "permissions": { "folders": "read" },
  "settings": [
    {
      "key": "importPicture",
      "type": "action",
      "label": { "en": "Choose a picture…", "zh-CN": "选择图片…", "zh-TW": "選擇圖片…" }
    },
    {
      "key": "showPicture",
      "type": "action",
      "label": { "en": "Show the picture in File Explorer", "zh-CN": "在资源管理器中显示图片", "zh-TW": "在檔案總管中顯示圖片" }
    }
  ]
}
```

It has a `key` and a `label` as other settings do, no `default` and no `options`, and it is not in
`pf.settings`. When the user presses it, the plugin of that fence gets the event `settingsAction`
with the key. A web plugin gets it in its page and in its `main.js`: handle it in one of them. The
press counts as a click. When the plugin does not run, PecoFence says so.

```js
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
```

There is no answer to the settings page: show in the fence what became of it. A file whose name
starts with the fence's id and a hyphen goes when that fence is deleted.

`pecofence-plugin-check` presses every button of a light plugin once. It fails when `main.js` has no
handler for `settingsAction`, and when a plugin uses one of the calls above without `api` 3 and
`minPecoFence` 0.6.0.
