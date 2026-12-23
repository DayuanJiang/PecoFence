# PecoFence: guide for coding agents

PecoFence is a Windows desktop organizer written in Rust (Win32, Direct2D, Composition), with a
settings page in one HTML file. This file holds what the code does not tell you by itself. For
setup, packaging and the list of crates read [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md).

## Check your change

```
python scripts/check.py          # after every change; add --ui after a change in ui/ or locales/
```

- On Windows it runs format, clippy, every unit test, the translation checks and the tests of the
  feedback and usage statistics services (`services/`).
- On Linux and macOS the app does not run. The unit tests are those of `core`, `ipc` and
  `plugin-host`, and clippy checks the Windows code through cargo-xwin, which brings the Windows
  SDK (`cargo install cargo-xwin`, needs clang). A plain `cargo clippy --target
  x86_64-pc-windows-msvc` fails there: a dependency compiles C code for Windows.
- `--ui` adds the settings page tests in a headless browser, about 100 seconds. For some of them:
  `node scripts/test-settings-ui.mjs --run --only="text of the test's name"`.
- CI runs the same checks on Linux in a job of its own, then builds, tests and packages on two
  Windows versions, about 13 minutes.
- CI has no desktop tests (mouse, keyboard, the real Windows shell). They are in
  `scripts/wintest` and need the maintainer's test boxes; its README says how much to run for
  which change. Without a box, try the change in an isolated instance (docs/DEVELOPMENT.md,
  "Build and run") and write in the pull request what you tried and what you could not try.
- A change in `site/`: `python scripts/build-site.py --strict --out .cache/site-check`.

## Where things go

- `crates/core` has no Windows APIs, so its tests run on every system. Put logic that can be
  decided without Windows there, with a unit test.
- `crates/platform` and `crates/render` wrap the Windows APIs. New `unsafe` code goes there, with
  a `// SAFETY:` comment.
- `crates/app/src/app/` has one file per feature; `mod.rs` owns the state and drains the command
  queue. `crates/app/src/fence_window/` is the window of one fence.
- Generated, never edited by hand: `bindings.rs` and `*_bindings.rs` in `platform` and `render`,
  and `crates/render/src/comp.rs`. Change the lists in `tools/bindgen`, then run
  `cargo run -p tool_bindgen` on Windows.
- `vendor/` holds patched copies of three crates; `Cargo.toml` says what each patch is for.
- Search these files, do not read them whole: `CHANGELOG.md`, `ui/settings.html`,
  `scripts/test-settings-ui.mjs` and the generated bindings.

## What breaks without a compile error

- **Log messages.** About half of the desktop tests wait for a line of the log. Before you remove
  or reword a `tracing` message, search for it in `scripts/wintest`.
- **Settings controls and menu rows.** Desktop tests compare lists of options and menu rows word
  for word. Search `scripts/wintest/tests` for the control's `data-bind` and for the text. The
  suite lines `fence-menus` and `menu-rows` cover the menus.
- **What the log may hold.** Users send the log with their feedback. An info, warn or error message
  is a fixed text; values go into fields, never into the message. A new text field has to be
  reviewed and listed in `crates/app/src/share_log.rs`, or `callsites_are_shareable` fails.
- **Texts people read.** The Simplified Chinese text in the source is the key
  (`i18n::text`, `i18n::format`, `t()`, `tf()`), and every file in `locales/` needs it. See
  [docs/LOCALIZATION.md](docs/LOCALIZATION.md).
- **README.md.** The translations in `docs/readme/` have the same headings, tables and images.
- **Paths in `core` tests.** They run on Linux too: build paths with `join`, without backslashes.
- **The configuration.** A file written by any earlier release has to load: a new field needs a
  serde default that keeps the behaviour of before.

## Behaviour

- Keep reads and writes of files, the network and calls into other programs off the thread of the
  windows: while it waits, every fence stands still.
- Files stay where they are unless the user moves or deletes them.
- When a change decides something (placement, order, fallback, retry), log one info line with the
  inputs and the reason. No lines per frame.
- Fonts, text sizes, colours and spacing change only when that is the purpose of the change.

## What goes with a change of behaviour

- `CHANGELOG.md`, under `## Unreleased`: what is different for someone who has the last release.
  A fault that was never released gets no entry.
- [docs/FEATURES.md](docs/FEATURES.md) (the complete feature list, in Chinese), and
  [docs/CLI.md](docs/CLI.md) for the command line. The manual's demos follow the settings page:
  [docs/WEBSITE.md](docs/WEBSITE.md).
- A new desktop test file gets a line in `scripts/wintest/suite.txt`.
- Comments, log messages and commit messages are in English. One topic per pull request.
