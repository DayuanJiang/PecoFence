# Public plugin methods

A plugin can expose operations to local clients of the PecoFence named pipe. Declare them in the
top-level `methods` array of `plugin.json`. Omitting it exposes an empty method list. Each call
belongs to a specific fence and runs with that fence's existing permissions. A CLI call supplies
no user gesture. Choose operations and return values that are suitable for local automation.

```json
{
  "methods": [{
    "name": "echo",
    "description": "Return the supplied text.",
    "inputSchema": {
      "type": "object",
      "properties": { "text": { "type": "string" } },
      "required": ["text"],
      "additionalProperties": false
    },
    "outputSchema": { "type": "string" },
    "mutates": false
  }]
}
```

Names are unique, start with an ASCII letter, and contain up to 64 ASCII letters, digits,
underscores or hyphens. Schemas use JSON Schema Draft 2020-12. Keep references within the schema
document, for example `#/$defs/noteId`. The host validates input before dispatch and validates the
handler's result before replying. The existing JSON message size limits apply, including envelopes.
Pass large identifiers as strings. An integer argument that would change value when converted
to a JavaScript number is rejected before the handler runs.
`mutates` tells clients whether a call can change state. Describe relevant side effects and
plugin-specific rejection codes in the method description.

```js
pf.methods.handle("echo", async ({ text }) => text);
```

Register once per runtime in the light plugin's `main.js` or in the web plugin's page script.
A web plugin's optional companion `main.js` continues to receive its usual page messages.
Return a JSON value or a Promise for one. Use explicit `null` for an empty result.
To return a domain error, throw an error with a string code, for example
`throw Object.assign(new Error("Save the draft first"), { code: "draft_conflict" })`.
Clients receive the message and `error.details.pluginCode`.

Handlers may overlap, including writes. The plugin owns its concurrency and draft rules.
A hidden fence can receive calls while its runtime has background permission. A paused runtime
returns `plugin_not_ready` until the fence runs again.
The caller can time out after delivery. Reloading a page or stopping a fence invalidates
pending calls for that runtime. Clients can read state to reconcile an uncertain write.

On a Windows desktop, run `uv run --offline --no-project scripts/wintest/plugin-methods.py target/release` after a workspace
build to exercise both runtimes over the named pipe in an isolated portable test instance.

Store adoption requires matching manifest validation, index fields, author documentation and
Self-check support in PecoFence-plugins. Set `minPecoFence` to the first published host version
that provides this API when that version is known.
