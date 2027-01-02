# PecoFence portable edition

Upgrading from the previous name? Exit the old application first and keep your
existing `config` directory. See the included [upgrade guide](UPGRADING.md).

Extract the complete ZIP and run `pecofence.exe`. Keep these files together:

- `pecofence.exe`
- `pecofence-watchdog.exe`
- `pecofence-shell.exe`
- `WebView2Loader.dll`
- `pecofence-cli.exe` (optional command-line control, see below)

Windows 10 1809 or later, or Windows 11 (x64), and Microsoft Edge WebView2 Runtime are required.

Right-click the tray icon to open Settings or exit. Under General, choose your
display language: English, Simplified/Traditional Chinese, Japanese, Korean,
German, French, Spanish, Portuguese (Brazil), Russian, Italian, Turkish, Polish or Follow system.

By default, settings are saved in `%APPDATA%\PecoFence\config.json`. Launch with
`--portable` to use a `config` folder beside the executable.
An empty file named `.portable` or `Portable` beside `pecofence.exe` does the same without the
flag, however the program is started (the ZIP does not contain this file: create it yourself).
A copy that reads `%APPDATA%` (the installer's, the Microsoft Store edition, or this ZIP started without the flag) offers
the layout of a `--portable` copy once, at its first start: see "Switching between the ZIP and
the installer" in the upgrade guide.
A `--portable` copy writes no startup entry by itself: the autostart toggle in
Settings shows whether Windows' entry starts this copy, and turning it on writes an
entry that starts it with `--portable`. An entry an earlier version wrote without
the flag gets it the next time the copy is started with `--portable`.

Double-click empty desktop space to hide/show fences. **Ctrl+Alt+Space** brings
them above other windows; type while they are there to search them. Drag a title to
move a fence; double-click it to roll up. **Settings → Tools** installs notes, a clock,
the weather and more from the plugin store (a portable copy keeps them in its own `config\plugins`
folder) and adds script fences of your own.

Automatic organizing rules only change group membership. File operations you
initiate, such as moving, renaming, copying and deleting, operate on real files.

**Settings → About → Check for updates** tells you when a newer version is out.
**Download and install** there, or **Update** on the card and in the tray menu, downloads
the new ZIP, replaces the program files in this folder and starts the new version; your
`config` folder and files you added stay. When the folder cannot be written, is on a FAT or
exFAT drive (many USB sticks) or the download fails, the download page opens instead: exit
PecoFence and extract the new ZIP over this folder. A copy installed with winget is upgraded
with `winget upgrade`.

Exit restores Windows desktop icons. If needed, use **Fix missing desktop icons**
in the tray menu, or **Show Windows desktop icons** in Settings → About.

`pecofence-cli.exe` lets a terminal or an AI coding agent configure the running app:
`pecofence-cli fence list`, `pecofence-cli describe`. Run it from this folder or add the
folder to PATH. `SKILL.md` describes the tool for agents such as Claude Code or Codex.

The ZIP is an unsigned portable build. It does not contain your configuration.
Languages work offline; the glass background uses static desktop wallpaper.
