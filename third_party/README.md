# Third-party files

`webview2/WebView2Loader.x64.dll` is the x64 loader from the Microsoft.Web.WebView2
NuGet package. Its license and package metadata are included alongside it.

The loader must be distributed beside `pecofence.exe`. The larger WebView2 Runtime
is installed separately and is not part of this repository or portable ZIP.

Downloaded NuGet archives and extracted build files remain local and are ignored.
The patched Rust Composition wrapper and its licenses are under
`vendor/windows-composition`.

`taffy/LICENSE` is the MIT license of the taffy crate (the file `LICENSE` of
DioxusLabs/taffy at the tag v0.16.1, the version Cargo.toml names). The published crate has
no license file, so `scripts/write-license-notices.py` takes this one for the notices.
