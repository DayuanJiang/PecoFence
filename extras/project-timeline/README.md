# Project timeline

An optional Rust script fence for projects with a start and an end date. It uses
PecoFence's glass and text, keeps editing in the fence, and stores its data locally.
The compact view shows names and dates; a wider fence also shows the year timeline.

Build it on Windows with Rust, then create a script fence from this folder:

```powershell
cargo build --locked --release
pecofence-cli fence create --script "$PWD\timeline.cmd" --title Projects
```

Click + to add a project, click a field to edit it, press Enter, then choose Save.
Select a project to edit it. Dates use `YYYY-MM-DD`; the arrows change the year.
The fence scrolls and resizes like any PecoFence tool fence.

This example needs a PecoFence build with the inline script-input, size and theme
notifications in this change. `data/projects.json` contains the projects;
back up that file if moving or deleting the example folder.
