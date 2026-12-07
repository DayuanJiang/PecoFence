# Microsoft Store (MSIX)

The Store build is the portable build wrapped in an MSIX package. The Store signs the
package after certification, so no code-signing certificate is needed.

## Files

- `packaging/msix/AppxManifest.xml`: manifest template. `runFullTrust` (desktop hooks,
  icon host, tray), Windows 10 2004 minimum (`10.0.19041.0`), x64, a `windows.startupTask`
  for run-at-logon, tile assets under `Assets\`.
- `packaging/msix/identity.json`: the identity Partner Center assigned
  (Product management > Product identity). These values are not secret and must match
  the manifest exactly or the upload is rejected.
- `scripts/make-msix-assets.py`: renders every Store/tile PNG from `site/assets/mark.svg` in
  the app-icon style (white mark on the indigo `#4768DE` rounded plate, the manifest
  `BackgroundColor`); `--preview .cache/icon-sheet.png` writes a contact sheet.
  `scripts/make-app-icon.py` renders the same icon into `crates/app/assets/pecofence.ico`,
  which `crates/app/build.rs` embeds into both executables.
- `scripts/make-msix.ps1`: builds, stages, indexes resources (MakePri) and packs
  (MakeAppx) into `dist/pecofence-<version>-x64.msix`.

## Build

```powershell
./scripts/make-msix.ps1              # build + pack, unsigned (upload this)
./scripts/make-msix.ps1 -SkipBuild   # reuse target/package/release
./scripts/make-msix.ps1 -TestSign    # also writes a self-signed copy for local installs
```

Requires the Windows SDK (`winget install Microsoft.WindowsSDK.10.0.26100`) and Python
with Pillow. The package version is `<Cargo.toml version>.0`; the Store requires the
fourth part to be 0.

Local install test: import `dist/pecofence-test-signing.cer` into
`Cert:\LocalMachine\TrustedPeople` (administrator), then
`Add-AppxPackage dist/pecofence-<version>-x64-testsigned.msix`. Exit the running
PecoFence first; both builds share the single-instance mutex.

## Certification notes

- Submission 1 (2026-09-14) failed policy 10.2.4.1 because the binaries imported
  `VCRUNTIME140.dll` from the Visual C++ Redistributable. `.cargo/config.toml` now links
  the MSVC runtime statically (`+crt-static`); verify with a dependency scan before
  uploading that only `api-ms-win-crt-*` (Universal CRT, part of Windows) and system DLLs
  remain.

## Behavior differences in the packaged build

- Autostart: HKCU writes are virtualized inside the package, so the Run-key code is
  skipped (`process::is_packaged()`). The manifest startup task is enabled by default. The
  in-app switch shows the state Windows keeps for the task (read at start and whenever the
  settings window is activated) and changes it with `StartupTask.RequestEnableAsync` /
  `Disable` on a worker (a packaged desktop app gets no consent prompt). Windows lets an app
  change only `Disabled` and `Enabled`: after the user turned it off in Settings > Apps >
  Startup or Task Manager (`DisabledByUser`) only they can turn it on again there, and a
  policy state (`DisabledByPolicy`, `EnabledByPolicy`) is fixed. For those three the page says
  why under the switch, and a click opens Settings > Apps > Startup. The log has
  `startup task state old=.. new=..` for each new state and `startup task set on=.. old=..
  new=..` for each click.
- Configuration: the Store edition reads and writes the real `%APPDATA%\PecoFence`, as the
  setup and the ZIP edition do, and the configuration stays after the package is uninstalled.
  Windows sends a packaged program's new files under `%APPDATA%` to the package's virtualized
  AppData (`%LOCALAPPDATA%\Packages\DayuanJiang.PecoFence_0bme5nfnaj27p\LocalCache\Roaming\`),
  but hands it the real folder when that exists and the package has none of the same name
  (checked 2026-10-17 with a test-signed 0.2.2 package, 2026-12-05 and 2026-12-06 with loose
  packages under the Store's identity on builds 20348 and 26100). So at each start, before the
  configuration is read (`crates/app/src/app/shared_folder.rs`): a real folder that is
  missing is made by a child process; the folder that 0.5.5 and earlier kept in the package is
  renamed to `PecoFence.before-shared` there (never removed by PecoFence; Windows removes
  it with the package) and its files are copied to the real folder and compared (when both
  folders hold a layout the user made, the one saved last shows and a card asks once about
  the other: see docs/UPGRADING.md); a probe
  file shows where Windows really puts a new file, and when that is the package folder
  after all the run goes on as 0.5.5 did. The log folder (`%LOCALAPPDATA%\PecoFence`) is left
  to Windows' rule as before: the package's `LocalCache\Local` when the Store edition was the
  first to start, the real folder when another edition's log was there first.
  Checks with a loose package: `scripts/wintest/tests/config-one-place.ps1`. Checked
  2026-12-07 with the Store-signed package (0.5.5.0 installed from the Microsoft Store, Windows 11
  build 26300): a child process of the packaged `pecofence.exe` has no package identity and
  makes its folder in the real `%APPDATA%`; this build, started inside that package's context
  (`Invoke-CommandInDesktopPackage`), renamed the folder in the package, and its probe file and
  its copies landed in the real folder; the published 0.5.5 then read and saved there. Not
  shown, because 0.5.5 has no such code: the package's own signed `pecofence.exe` doing the
  rename.

## Submission checklist (Partner Center)

1. Pricing and availability: free (base price 0 USD), all markets.
2. Properties: category Productivity, no personal data collected (no privacy policy
   URL), display mode PC, support URL and website.
3. Age ratings: IARC questionnaire, utility with no user-generated or online content.
4. Packages: upload `dist/pecofence-<version>-x64.msix`.
5. Store listings: all eleven app languages (en-US, zh-CN, zh-TW, ja, ko, de, fr, es,
   pt-BR, ru, it). Review the second revision at
   `dist/store-listing-v2/index.html`. Rebuild from its local native captures with
   `uv run --with pillow python scripts/make-store-v2.py`.
   Its `PecoFence-store-v2.zip` contains five native screenshots, matching localized
   captions and copy, 1920×1080 Super hero art, and a 300×300 app icon.
   The separate campaign images contain added headlines and are for design review
   or promotion, not the Store screenshot fields. The ZIP's `trailer/` folder holds the
   current 30-second trailer (v3) and its thumbnail; `listings/<locale>/releaseNotes.txt`
   has the release notes. See [revision 2](store/V2.md).
6. Submission options: certification notes explaining that the app hides the real
   desktop icons by design and restores them on exit (Restore Windows desktop icons in
   the tray menu).

Store ID `9MV6WG3XNWSX`; listing URL <https://apps.microsoft.com/detail/9MV6WG3XNWSX>.
