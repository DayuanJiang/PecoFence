// The shortcut's command goes on to the page, which puts the caret into its box.
"use strict";
const MARK = "main-1";
pf.on("command", () => pf.post({ mark: MARK, focus: true }));
pf.on("message", () => pf.post({ mark: MARK }));
