# Optional projects

`pecofence-promo/` contains the Remotion source for the product videos. It is
independent of the Rust desktop application and is not built by the app's CI.

`project-timeline/` is an optional Rust script fence for project date ranges.
It has its own Cargo workspace and keeps project data in its local `data/` folder.

Recordings, audio renders, screenshots, Node dependencies and final videos remain
local. See the project's README and capture/generation scripts to regenerate them.
