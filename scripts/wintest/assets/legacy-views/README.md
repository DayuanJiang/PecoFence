# Recorded views of light plugins

What `legacy-pixels.ps1` shows, one view after the other, to prove that a change of the row
drawing leaves the rows of today's plugins as they are, pixel for pixel.

- `views/<plugin>-<en|zh>-<n>.json`: views the 20 light plugins of the store (DayuanJiang/PecoFence-plugins
  at a98382b) showed in `pecofence-plugin-check <plugin> --seconds 6 --lang <en|zh-CN>` at PecoFence 88cfa13f,
  without the network: of each plugin and language the view it rested on and up to three earlier
  ones that use a row field the others do not.
- `views/kit-<plugin>-<n>.json`: the same for the kit's own test plugins (assets/plugin-view,
  plugin-ui, seeing, clock-sample, drag-demo), which use the row fields the store's
  plugins show only with the network or with data (spans, a to-do, blur, pictures, a chart, a slider).

The views are fixed text: no clock, no network and no random number is in them. A view's picture
(`pic.png`) is drawn by the steps into the plugin's data folder.

Recorded with a line added to crates/plugin-check/src/main.rs for the recording only (each
`show` call's argument appended to a file) and not kept.

Three recorded views are not here: the note views of the store's notes plugin and of the kit's
viewnote. A view with a note makes the fence a note, which the note's own drawing shows (no row
is drawn), and its picture differed between two runs of one build.
