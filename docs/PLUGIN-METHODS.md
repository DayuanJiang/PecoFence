# Methods a plugin offers

A plugin can offer methods to programs on the same computer: a script or a coding agent asks for
one with `pecofence-cli plugin call` ([CLI.md](CLI.md#what-a-plugin-offers-its-methods)), and the
plugin's own code answers. This needs PecoFence 0.5.7.

To run a command from a button in Settings, use a [settings action](PLUGIN-DATA.md).
CLI methods cannot invoke an action, open its file picker or supply a click for Explorer.

Any program that runs under the user's Windows account can call a method. Offer what is fine to be
asked by one, and say in the description what it changes.

## plugin.json

```json
{
  "methods": [
    {
      "name": "add",
      "description": "Adds a task at the end of the list and returns it.",
      "inputSchema": {
        "type": "object",
        "properties": { "text": { "type": "string", "description": "The task, one line" } },
        "required": ["text"],
        "additionalProperties": false
      },
      "outputSchema": {
        "type": "object",
        "properties": { "id": { "type": "integer" }, "text": { "type": "string" } }
      },
      "mutates": true
    }
  ]
}
```

All five fields are needed. A name has up to 64 letters, digits, `_` and `-`, starts with a letter
and is used once. The description is in English: agents read it. `mutates` says whether a call can
change something; PecoFence shows it to the caller and does not act on it.

### What a schema may say

The schemas are JSON Schema. PecoFence checks this part of it:

| Keyword | Value |
|---|---|
| `type` | `"object"`, `"array"`, `"string"`, `"number"`, `"integer"`, `"boolean"`, `"null"`, or a list of them |
| `properties` | an object with a schema for each name |
| `required` | a list of names that must be there |
| `additionalProperties` | `false`: no other names (`true` or left out: any) |
| `items` | one schema for every entry of an array |
| `enum` | a list of the values that are allowed |
| `minimum`, `maximum` | the least and the largest number allowed |

`title`, `description`, `default` and `examples` are for the reader. `{}` takes any value.
PecoFence refuses a plugin whose schema has any other keyword (`$ref`, `oneOf`, `pattern`,
`maxLength` and so on), as it would not check it: check such things in the handler.

## The handler

```js
if (pf.methods) {
  pf.methods.handle("add", async ({ text }) => {
    if (list.length >= 200) throw Object.assign(new Error("The list is full"), { code: "full" });
    // ...
    return { id: 7, text };
  });
}
```

Register each method once, while `main.js` runs, or in the page's script for a web plugin (its
`main.js` does not get the calls). PecoFence before 0.5.7 has no `pf.methods`: with the `if` the
plugin runs there as before; without it, set `minPecoFence` to `0.5.7`.

- The handler gets the arguments, checked against `inputSchema`, and returns a JSON value or a
  Promise of one: `null` when there is nothing to say. What does not fit `outputSchema` reaches the
  caller as an error.
- To refuse a call, throw an error. The caller gets its message, and its `code` when it has one.
- A call is no click of the user: `pf.open`, `pf.launch`, `pf.menu` and what else needs a click are
  refused. All other permissions are those of `plugin.json`.
- The caller waits 15 s unless it asked for another time. An answer that comes later is dropped.
- Calls can come at any time and one before the last has been answered.
- A light plugin gets a call while its fence is rolled up or hidden. Its timers (`pf.after`,
  `pf.every`) stand still there unless it has the permission `background`: do not wait for one. A run
  has the usual 50 ms; calls that come quickly one after another wait for the plugin's time.
- The page of a web plugin that is hidden is woken for a call.
- Arguments and result have at most 1 MB as JSON. JavaScript keeps integers up to 2^53 exactly; a
  larger one in the arguments is refused: use a string for a long id.

`pecofence-plugin-check` calls every method of a light plugin once with small arguments that fit
(`default`, the first of `examples` or `enum`, else the least of its type) and fails when there is no
handler or the result does not fit.
