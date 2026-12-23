# Contributing

Start with [development setup](docs/DEVELOPMENT.md). Keep changes focused and
describe the behavior being fixed or added.

Before submitting a change:

```powershell
python scripts/check.py
```

It runs format, clippy, the unit tests, the translation checks and the tests of the feedback
and usage statistics services (`services/`).
For settings changes add `--ui`: it runs the settings page tests in a headless browser.
Include the Windows build/DPI used for any native UI verification.

[AGENTS.md](AGENTS.md) lists what a change here breaks without a compile error, and which
documents go with it. It is written for coding agents and holds for people too.

Translation contributions are welcome. See [LOCALIZATION.md](docs/LOCALIZATION.md)
for catalog keys, placeholders and adding languages. Preserve user-provided text
and do not introduce network requests for translation.

Please keep build outputs, local configuration, crash dumps, recordings and
credentials out of commits. The optional `extras/pecofence-promo` project has its
own Node dependencies; the desktop application does not need Node to build.
