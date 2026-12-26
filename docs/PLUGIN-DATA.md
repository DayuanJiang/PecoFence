# Plugin files, settings actions and data retention

Use API 3 and set `minPecoFence` to at least `0.5.8` for these features. This is the proposed
first release in this branch. A stock 0.5.7 host supports [methods](PLUGIN-METHODS.md) but
does not implement these APIs. The examples work with a web page. A light plugin registers
the same handler in `main.js`.

## plugin.json

```json
{
  "id": "picture-journal",
  "version": "1.0.0",
  "name": { "en": "Picture journal" },
  "description": { "en": "Keep a picture in each fence." },
  "author": "Example",
  "layer": "web",
  "api": 3,
  "minPecoFence": "0.5.8",
  "permissions": { "folders": "read" },
  "settings": [
    {
      "key": "importImage",
      "type": "action",
      "label": { "en": "Import PNG", "zh-TW": "匯入 PNG", "zh-CN": "导入 PNG" }
    },
    {
      "key": "exportImage",
      "type": "action",
      "label": { "en": "Export PNG", "zh-TW": "匯出 PNG", "zh-CN": "导出 PNG" }
    }
  ],
  "dataRetention": {
    "deleteOnUninstallLabel": {
      "en": "Delete my journal and path history on uninstall",
      "zh-TW": "解除安裝時自動刪除隨手記與路徑紀錄",
      "zh-CN": "卸载时自动删除随手记和路径记录"
    }
  }
}
```

Only `pf.folder.reveal` in this example needs `folders`. Omit it for a plugin that works
entirely with private files and native import and export dialogs. None of these features
requires `system`. The settings actions and `dataRetention` are independent and optional.

## One button per fence

```js
const picture = pf.fence.dataId + "-cover.png";

pf.on("settingsAction", async event => {
  if (event.key === "importImage") {
    const file = await event.openFile({ extensions: ["png"] });
    if (!file) return;
    await pf.data.writeImage(picture, await file.readBase64());
  } else if (event.key === "exportImage") {
    const parts = await pf.data.readImage(picture);
    await event.saveFile({ suggestedName: "cover.png", base64: parts });
  }
});
```

Register in the web page even when the plugin also ships a background `main.js`.
The button has no stored value and never appears in `pf.settings`. The event goes to the
running instance of the selected fence. Await all work in the handler. Throw or reject to
report a failure. Settings reports completion, a missing handler, a stopped instance, busy
state, failure or timeout. Cancelling a picker is quiet. There is a 30-second deadline,
paused while the native dialog is open and reset when it closes. A timeout ends the file
access granted by this action. It cannot undo work already completed by the plugin.

Each action can ask for **one** native dialog. The file is available only to that action.
The plugin gets neither a path nor a persistent folder grant. A CLI method cannot trigger a
button or use its picker. Calls and actions on the same fence cannot overlap.

| Operation | Result |
|---|---|
| `await event.openFile({ extensions: ["json", "zip"] })` | `null` on cancel, or an object with `name` (base name), `size` in bytes, and a one-use async `readBase64()` returning an array of strings |
| `await event.saveFile({ suggestedName: "journal.zip", base64: parts })` | `true` after writing, `false` on cancel. Windows asks before overwriting. |
| `await pf.data.writeImage(name, parts)` | Replaces a private picture after validation. Resolves with `null`. |
| `await pf.data.readImage(name)` | An array of Base64 strings. Join with `""` for a single encoding. A missing or invalid file rejects. |

The plugin defines the backup format and validates incoming content. The open dialog takes
1–16 extensions without dots. The save dialog uses the suggested name's extension. Supported
extensions are `txt md json csv log ics png jpg jpeg gif webp zip jsonl bin`. The host checks
the final selection again and refuses protected locations. Use `bin` for a custom format.
An image export must be a valid image matching the requested extension.

## Files and limits

For a web plugin, call reveal directly from a click in the fence. The host consumes one
recent press. For a light plugin call it in a user input handler, before awaiting other work.
Both calls select an existing regular file in Explorer, resolve with `null` and reject on
failure. A timer or a method call supplies no click.

```js
document.querySelector("#show-cover").onclick = () => pf.data.reveal(picture);
// selectedPath is an absolute path under a folder picked for this fence.
document.querySelector("#show-project").onclick = () => pf.folder.reveal(selectedPath);
```

Private names and suggested export names contain 1–64 ASCII letters, digits, dots,
underscores or hyphens. No leading or trailing dot, path component or device name is
allowed. Folder reveal requires read access or higher and a current grant. The host checks
both the requested and resolved path, rejects parent traversal, reparse points and hard links.

Use standard Base64 without a data URL prefix. Supply one string, fragments of a single
encoding, or separately encoded blocks. The bridge sends at most 192 KiB of decoded data
per part, within the existing message limit. Transfers expire after 30 seconds of inactivity.
Up to two transfers per fence and eight overall may be active. Keep individual files within
20 MiB and the private directory within 200 MiB. The plugin's own memory limit still applies.
Private image writes support decodable PNG, JPEG, GIF and WebP up to 4096 pixels per side,
subject to the installed Windows codecs. They store the original bytes.

## Uninstall and reinstall

The checkbox in plugin details applies to **all** fences of the plugin. Only the user
controls it. Without a declaration, the previous uninstall behavior applies.

* Unchecked by default, PecoFence moves the private file directory aside and keeps each
  instance's data identifier, title and native note. Store drafts, images and path history
  in `pf.data` before uninstall. A path string is only a hint. Ask the user to grant access
  again. Keep credentials in secret settings and out of these files.
* Reinstalling the same store plugin with the same ID and author restores its data.
  A locally approved plugin also needs the same source directory. Local and store installs
  have separate archives. Each saved instance gets a fence on the current layout. Use
  `pf.fence.dataId` for persistent file names. It initially equals `pf.fence.id` and follows
  the data when the runtime fence ID changes. Use `pf.fence.id` for runtime addressing.
* Retention does not preserve folder grants, plugin settings, secrets, cookies, IndexedDB,
  localStorage or a WebView profile. Migrate browser-only content into private files before
  uninstall. A normal upgrade keeps the existing profile. A change of owner or removal of the
  declaration requires removing the old installation first.
* If preservation fails, uninstall stops and reports an error. An interrupted move leaves a
  recovery record. Recovery refuses to overwrite an existing data directory.
* With the box checked, confirmation deletes private files, native notes and the matching
  retained archive. The host never follows stored paths to delete external projects or
  exported backups.

## Store validator coordination

In PecoFence-plugins, accept and preserve the new fields in the signed index, compare them
with the package and enforce API 3 and the release floor. Keep older clients able to read
the rest of the index when they skip an unsupported entry.

* Accept `action` among the 20 settings. Require a unique 1–32 character ASCII alphanumeric
  key and localized labels up to 60 characters. Reject `default` and `options` even if empty.
* Accept `dataRetention` with only `deleteOnUninstallLabel`, up to 160 characters per locale.
  Both kinds of labels require English and nonblank translations without control characters.
* Add the public methods above, `pf.fence.dataId` and `settingsAction` to any API allowlists
  and browser mocks. Exercise each declared action, including picker cancellation. Keep
  private transport calls out of the public manifest and CLI method list.
* Use the updated `pecofence-plugin-check` for light plugins. It simulates a cancelled
  picker and reports unhandled actions. Test web handlers in a browser harness separately.
