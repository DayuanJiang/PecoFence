# Microsoft Store (MSIX)

The Store build is the portable build wrapped in an MSIX package. The Store signs the
package after certification, so no code-signing certificate is needed.

## Files

- `packaging/msix/AppxManifest.xml`: manifest template. `runFullTrust` (desktop hooks,
  icon host, tray), Windows 10 2004 minimum (`10.0.19041.0`), x64, a `windows.startupTask`
  for run-at-logon, the execution aliases of `pecofence.exe` (for the sign-in task, see below)
  and `pecofence-cli.exe` (an Application entry of its own), 「新建栅栏」 in Windows' desktop
  menu (`windows.comServer` and `windows.fileExplorerContextMenus`), tile assets under
  `Assets\`.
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

Requires the Windows SDK (`winget install Microsoft.WindowsSDK.10.0.26100`), Python
with Pillow, and cargo (the licence notices are read with `cargo metadata`). The package
version is `<Cargo.toml version>.0`; the Store requires the fourth part to be 0.
`-Version 0.5.6` sets it without a version commit.

With `-SkipBuild` the script takes four exes from `<TargetDir>/release`: `pecofence.exe`,
`pecofence-watchdog.exe`, `pecofence-shell.exe` (the shell helper, from 0.5.6 on) and
`pecofence-cli.exe`, and from 0.5.7 on `pecofence_menu.dll`; without one of them it stops at
the copy. The DLL is in no other edition's files: the Release workflow keeps the tag's build of
it as the artifact `pecofence-store-menu` of its run (90 days; `gh run download <run> -n
pecofence-store-menu`). `-TestSign` needs an
interactive session: over ssh `New-SelfSignedCertificate` and `signtool` with a `.pfx` are
refused (NTE_PERM). The release workflow on GitHub makes the ZIP and the setup only, never
this package.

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
- The Windows App Certification Kit (10.0.26100.7705) on the package of 0.5.6, a test-signed
  copy on build 26100 (2026-12-10): overall PASS. Two optional items fail: "One package
  should not define more than one app in the manifest", new with the second Application,
  and "references to process launch APIs and blocked executables", which the package of
  0.5.5 has as well. The kit is not Partner Center's package validation: a first package of
  0.5.6, whose second Application was hidden, had the same kit result and was refused at the
  upload (see "Partner Center refuses an Application that is not shown" below). The kit's
  "High-DPI support" warned about `pecofence-cli.exe` while that was an Application of its
  own (overall WARNING); the exe says PerMonitorV2 in its manifest since
  (`crates/app/build.rs`), which changes nothing for a program without a window. Run it
  elevated in an interactive session: `appcert.exe reset`, then `appcert.exe test
  -appxpackagepath <msix> -reportoutputpath <xml>`; it takes under a minute and starts no
  program of the package.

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
- Start at the sign-in: Windows runs the manifest's startup task after the programs of the Run
  key (27 to 46 s after the sign-in on a PC with about ten of them). While the startup switch
  is on, the Store edition therefore keeps a sign-in task in the Task Scheduler's library,
  `PecoFence start at sign-in (<user name>)`, registered through the Task Scheduler's COM
  interface as the signed-in user (`crates/platform/src/signin_task.rs`; the definition and
  the reasons for its settings: `crates/core/src/signin_task.rs`). Its action is the package's
  execution alias of `pecofence.exe` with `--autostart`. Only a package the Store signed
  registers it (`Package.Current.SignatureKind`): a test-signed or loose package never does.
  The task follows Windows' startup switch (registered or renewed when it is read as on,
  deleted when it is read as off; a start by the task with the switch off deletes the task
  and ends with exit code 2). The manifest's startup task stays as the fallback, and its
  later start ends quietly when PecoFence runs. After an uninstall the task stays, starts
  nothing (the alias is gone) and is deleted by Windows when its trigger has ended, 30 days
  after the last start. The manifest has two Application entries for it: Windows takes one
  `windows.appExecutionAlias` extension per Application, so the main program's alias is on
  `PecoFence` and the alias of `pecofence-cli.exe` is on a second entry,
  `PecoFenceSettings`; started through its alias, PecoFence is the application
  `…!PecoFence`, as from the Start menu.
- 「新建栅栏」 in Windows' desktop menu (from 0.5.7 on): the registry key that the other
  editions write would stay inside the package, so the manifest declares a command for the item
  type `DesktopBackground` (`crates/deskmenu`, `pecofence_menu.dll`). Windows 11 shows such a
  command in the menu itself, the registry's entries only under "Show more options". Windows
  loads the DLL into a helper process of its own (`dllhost.exe`, which ends some seconds after
  the last menu) at a right-click on the desktop, never in a folder window. The command shows
  its row while PecoFence keeps a hidden window of the class `PecoFence.DesktopMenu`, whose
  title is the row's text; a click posts to that window. The log has `「新建栅栏」 offered to
  Windows' desktop menu`. An uninstall takes the row along. Steps:
  `scripts/wintest/tests/store-desktop-menu.ps1`.
  - Windows 11 shows its menu without waiting for the command: a DLL that answered 4 s late had
    its row added 4 s after the menu was up. Starting the helper process takes too little time to
    be seen (the row was there with the menu in 18 of 18 first right-clicks).
  - Windows takes a new package's command over some seconds after the install (build 26100): a
    right-click 8 s after an update lacked the row and one 12 s after it had it; on a box that never
    had the package it was missing at 22 s and there at 30 s. It comes by itself, whether the
    desktop was right-clicked before or not.
  - Helper processes started (Windows' record of process starts, 45 right-clicks, build 26100): one
    for each right-click on the desktop, 0 in folder windows (empty space, a folder, a file; the
    Desktop folder in a window too).
  - Windows knows the item type (`desktop10:ItemType`) from Windows 11 22H2 (build 22621) on.
    An older one leaves the entry out and installs the package all the same (tried on build
    20348): there the Store edition has no row, and Settings does not show the switch.
  - The item type of a folder's empty space, `Directory\Background` of `desktop5:ItemType`, is
    no way around that: build 20348 never asks a command of that type, and Windows 10 does not
    show Windows Terminal's (microsoft/terminal#14979). Windows 11 asks it in every folder window
    too.
- The second Start menu entry: `PecoFenceSettings` is `pecofence.exe --open-settings`,
  and the Start menu shows it under the settings window's title in the display language
  (「PecoFence 设置」, "PecoFence Settings"; `ms-resource:SettingsEntry`, written by
  `scripts/make-msix.ps1` from `locales/<language>.json` for the manifest's thirteen
  languages). While PecoFence runs it opens the Settings window in the running copy, at
  once; when PecoFence does not run it starts PecoFence, and the Settings window opens when
  it is up (`crates/core/src/second_start.rs`). The entry is there because the Store refuses
  an Application that the Start menu does not show ("Partner Center refuses an Application
  that is not shown" below). In the package of 0.5.6 the entry has no argument, because a
  second start with any argument ended quietly then: there it opens Settings as a second
  start from the first entry does (not within 30 s of PecoFence's start), and starts
  PecoFence without the Settings window when none runs.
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

## The sign-in task in a package flight

State on 2026-12-10: the flight "0.5.6 sign-in task" (the known user group "PecoFence flight
testers", ranked above the non-flighted submission) has the package of 0.5.6 with the
visible second entry. It was submitted at 00:24 JST, had passed certification twelve minutes
later without a note and was in the Store for the group by the morning. The rows below run
on it; row 1 is its update row (the public 0.5.5 to the flight's 0.5.6), and row 10 waits
for the next package. A first package, with the second Application hidden, was refused at
the upload (see "Partner Center refuses an Application that is not shown"). After the rows
below the same package went into the public Submission 24, copied from the flight on the
Packages page ("Copy packages from package flights", the package's box, "Use selected
package(s)"; the package of 0.5.5 is marked for removal and leaves at Save), and was
submitted for certification on 2026-12-10 at 14:59 JST with the What's new of
`docs/store/v2-i18n` in thirteen languages.

What the flight showed on 2026-12-10, on a Windows 11 guest (build 26300) and a Windows 10
22H2 guest, each updated from the public 0.5.5 through the Store with the testers' account
(rows 1 to 5, 7, 11 and the entry of row 2; no row failed):

- The update (row 1): the Store does not install it while PecoFence runs. Its downloads page
  lists PecoFence with "App was in use" and an Update button; that button installs it within
  30 s and PecoFence comes back by itself. Then: 0.5.6.0 with the Store's signature, the task
  `\PecoFence start at sign-in (<user name>)` with the main program's alias and
  `--autostart`, an end 30 days ahead, priority 4, no time limit, both battery settings off,
  the user's own rights; four alias files; the fences as before; `sign-in task registered`.
- A sign-in (rows 4 and 5): the task starts `pecofence.exe` 0.22 to 0.68 s after the sign-in;
  it waits 0.3 to 0.6 s for Explorer's desktop; `startup done` 1.3 to 1.7 s after the sign-in
  on Windows 10 and 1.6 to 3.5 s on Windows 11, where 0.5.5 took 15.1 to 17.3 s and 9.8 to
  16.3 s on the same guests. `this run was started by the sign-in task` and `renewed=true`
  each time. With the shell held back 8 s by a logon script it waited 8.0 and 8.4 s and was
  done 0.2 to 1.2 s after the shell's desktop. No console, no terminal, no dialog of
  PecoFence and no Settings window at any sign-in (Explorer showed its own box
  "Personalized Settings" once, at the first start after the update).
- The package's own startup task came 15 to 18 s after the sign-in on Windows 10 and 17 s
  (sign-out and in) or 42 to 43 s (two cold boots) on Windows 11; its start ended by itself
  after 37 to 458 ms with exit code 0, and one `pecofence.exe` was left.
- Defender (row 3; real-time, behaviour and cloud protection on): no detection and no event
  at the registration, after a quick scan and at every sign-in.
- The switch (row 7): off and on in PecoFence's settings deletes and registers the task at
  once. Off in Windows, then a sign-in: the task's start ends after 0.4 s with exit code 2,
  no fences, the task is gone and the package's startup task starts nothing; on again and
  PecoFence opened: registered again.
- Uninstall with the switch on (row 11): the task stays, the Task Scheduler cannot start it
  at the next two sign-ins (0x80070002), no window and no box.
- The second entry (row 2): Start has "PecoFence" and "PecoFence Settings"; it opens Settings
  in the running copy (one process) and starts PecoFence with its fences when none runs;
  `pecofence-cli fence list` answers through its alias.
- Not run in this flight: rows 6, 8, 9, 12 and 13, the clock 31 days ahead of row 11, load
  with one processor, the entry within 30 s of a start, and the pages of installed apps,
  startup apps, "Open with" and the app execution aliases by eye.

Nothing with autostart runs on a build of our own (unsigned builds that registered a sign-in
task were taken by Microsoft Defender in October 2026), so the sign-in task is proved with
Store-signed packages only: a package flight to a known user group, before the public
submission. Needed: the group with the testers' Microsoft accounts in Partner Center, the
flight's submission, and a tester account signed in to the Store app on each test PC
(Windows 11 and Windows 10 22H2, Defender's real-time, behaviour and cloud protection on).

The route (decided 2026-12-09):

- The flight's package is the release's own package: made after the tag, from the four exes
  of the released ZIP on the release page and `pecofence_menu.dll` of the same Release run (the build GitHub's Release workflow made for the
  tag, so the Store's exes are the published ones, byte for byte, and their hashes match the
  release page), with `scripts/make-msix.ps1` (docs/RELEASING.md). Never from a test build
  and never from a CI run of the release's pull request: each build gives other bytes. The
  Store wants the fourth part of a package's version to be 0, and two
  packages of one architecture cannot have the same version, so a version number is uploaded
  once: a package made from other exes would use it up. (A rehearsal package of 2026-12-09,
  made from a dev box build whose exes still said 0.5.5, proved the packaging, the
  registration and the certification kit's result and was not uploaded for that reason.)
- It goes to the flight first, so the flight starts after the tag; the GitHub release, the
  setup and the ZIP do not wait for it. The rows below run on the test PCs.
- After they pass, the same package is copied into the public submission: on the Packages
  page of a new submission Partner Center offers to copy packages from a package flight, so
  nothing is uploaded a second time. The same validation rules apply to it there.
- If a row fails, the fix takes the next version number, goes to the flight in the same
  way, and the public Store edition stays on the version it has (0.5.5 for the first flight)
  until a package has passed.
- In Partner Center: Customer groups (a known user group with the testers' Microsoft
  accounts), then on the product's overview "Create new package flight" (a name, the group,
  the rank above "Non-flighted submission"), the package on the flight's Packages page, Save,
  "Submit to the Store". A flight has no listing. Its draft's Delete removes the flight.

In this order, each step on fresh snapshots where it says so (flight A is the package under
test):

1. Public version to flight A through the Store (the update row). The log has `sign-in task
   registered` with `renewed=false` (and neither `the Store did not sign this package` nor
   `not registered, the package has no alias of the main program`); both aliases of
   `pecofence.exe` are there (`%LOCALAPPDATA%\Microsoft\WindowsApps` and the package's folder
   in it); the fences and settings of the version before are as they were.
2. The command line program and the second entry. `pecofence-cli fence list` in a terminal
   reaches the running PecoFence and answers (before and after the update); on a PC where the
   user had turned `pecofence-cli.exe` off under Windows' app execution aliases before the
   update, it is still off after it. Start's list and the search have two entries, PecoFence
   and the settings entry under its name in the display language; one entry as before in
   Settings' list of installed apps, in the Startup list and in "Open with". The second entry
   clicked while PecoFence has run for more than 30 s opens Settings in the running copy (one
   process, one tray icon); clicked while PecoFence does not run it starts PecoFence. Shown
   without a sign-in on build 26100, with the package's files as a loose package without its
   startup task (2026-12-10): Settings after 0.3 s in the running copy, from the apps folder
   and from Start's search alike; a start with the fences when it does not run;
   `pecofence-cli --version` and `fence list` from cmd.exe; all four alias files; the name
   Windows gives for the entry in each of the twelve languages.
3. Defender at the registration, on fresh snapshots of both systems: no detection, no event,
   a quick scan, the exe and the task still there. In the Task Scheduler: the name, the
   description, the trigger with its end date, the settings.
4. Three cold sign-ins on each system: seconds from the sign-in (System event 7001) to the
   process and to `startup done` in the log; `this run was started by the sign-in task`; no
   window and no error box at any moment (a window watcher from the sign-in on); tray icon,
   wallpaper and hidden desktop icons right at once; one process after the package's own
   startup task came, and no Settings window; `renewed=true` at each start.
5. The shell late (held back 8 s by a logon script) and the PC under load (one processor,
   busy threads), on each system. The task starts PecoFence 0.3 to 0.8 s after the sign-in,
   before the shell; a start with `--autostart` waits for Explorer's desktop with no window of
   its own and without a limit (`sign-in start: Explorer's desktop is not there yet`, then
   `... is there, the start goes on` with `waited_ms`). Expected, as measured without a task
   (`scripts/wintest/tests/start-before-shell.ps1`, Explorer away for 8 s and for 70 s in a
   running session on build 26100, four runs): nothing of PecoFence on screen and no message
   box until the shell's window is there; the fences 1.0 to 1.7 s after it, the tray icon 1.0
   to 1.4 s, the Windows icons hidden 1.1 to 1.8 s, the wallpaper read 0.3 to 1.1 s; one
   process.
6. A program opened from a fence after a start by the task: normal priority; what ending the
   task in the Task Scheduler does to PecoFence and to that program.
7. The switch: off in Task Manager while PecoFence runs, then a sign-in: no fences, the task's
   last result 2, the task gone, and the package's startup task does not start it either; on
   again in Windows' settings and PecoFence opened: registered again. Off and on in PecoFence's
   own settings: deleted and registered at once. How long the read of the switch takes at a
   start by the task (the time between the task's start and the log's first line).
8. A second, standard user who never opened PecoFence: nothing starts at that sign-in and no
   task is registered; after that user opened PecoFence once: a task of their own, and each
   user's sign-in starts their own.
9. A notebook, if one is at hand: a sign-in on battery, and the power plug pulled while
   PecoFence runs.
10. An update with the task untouched: the next sign-in starts the new version, the task's
    definition is the same, §renewed=true§. This needs a second package with a higher version
    after flight A, and there is one only with the next version (or with a fix, when a row
    failed): it is run at that package's flight, and is not a condition for copying flight A
    into the public submission. Until then: the task's action has no version in its path,
    and an update of a stand-in package wrote all four alias files again (build 26100).
11. Uninstall with the switch on, two sign-ins: no window, no box, the task's last result.
    Then the clock 31 days ahead: when the task leaves the library (at the end time, at a
    sign-in, at a restart).
12. Install again, a sign-in before PecoFence was opened: whether the task that was left
    starts it, and what Windows reports for the switch then. After the first start: registered.
13. Last, on a PC with many startup programs (27 to 46 s today): the seconds to the fences.

### Partner Center refuses an Application that is not shown (2026-12-09)

Windows takes one execution alias extension per Application, and the sign-in task starts
PecoFence through an alias of `pecofence.exe` beside the one of `pecofence-cli.exe`, so the
package has two Application entries. In the first package of 0.5.6 the second one was the
command line program with `AppListEntry="none"`, so that the Start menu kept one entry.
Uploaded to a package flight on 2026-12-09, it was refused by the Packages page before
anything could be saved:

> Package acceptance validation error: The package file pecofence-0.5.6-x64.msix specifies a
> headless app. You don't have permission to create a headless app. Please update
> AppListEntry="none" in the AppxManifest file and also ensure you have the waiver
> "HeadlessAppBypass" associated to this app.

An Application that the Start menu does not list is a "headless app" for the Store and needs
a waiver from Microsoft, which this product does not have. The check runs at the upload, not
at certification, and the Windows App Certification Kit does not have it: the same package
passed the kit and registered on build 26100 and on Windows 10 (19045). A package with a
changed manifest is uploaded to a flight's draft early; that is the only place where this
validation shows. A refused upload does not use its version number up: a second 0.5.6.0 was
taken afterwards.

What the package of 0.5.6 has instead (uploaded and accepted on 2026-12-10): the second
Application is shown. It is `pecofence.exe` under the settings window's title and carries
the command line program's alias; everything else is the tag's manifest, and the exes are
the released ones, so the sign-in task is the released one. Two things were learned on the
way:

- In 0.5.6 the entry has no argument. With `uap10:Parameters="--open-settings"` it opened Settings
  only when PecoFence did not run: a second start of `pecofence.exe` with any argument ends
  quietly in 0.5.6 (the single-instance branch of `crates/app/src/main.rs`; that is how
  `--autostart` and `--update-probe` stay silent), and only one
  without arguments asks the running copy for its Settings window. Since the version after
  0.5.6 a second start with `--open-settings` alone tells the running copy too, whatever
  its age, and the entry has the argument again, so that it opens Settings at a first start
  as well (`scripts/wintest/tests/second-start-settings.ps1` and, as a loose package,
  `store-second-entry.ps1`).
- Its name is a string resource. `scripts/make-msix.ps1` writes `Strings/<language>/
  Resources.resw` for the manifest's languages before `makepri` runs, takes the language
  resource packs out of makepri's configuration (a single msix loads `resources.pri` only)
  and removes the folder before packing. Two dashes in a comment of the manifest make
  makepri fail (PRI191, "Incorrect syntax was used in a comment").

Looked at and not taken for 0.5.6:

- One Application and no alias of the main program (the manifest of 0.5.5 plus Turkish). The
  released exes then find no alias and register no task (`sign-in task: not registered, the
  package has no alias of the main program`), so the Store edition would start as 0.5.5 did.
  That package was built and checked and is kept as the fall-back, should the flight fail.
- One Application, and the task's action the alias of `pecofence-cli.exe` with a command
  that starts `pecofence.exe --autostart`. A console program started by the Task Scheduler
  gets a console window: of size zero for 16 to 760 ms on build 26100, and a Windows Terminal
  window of 1044 x 635 for 0.1 to 0.8 s at every sign-in on Windows 11 26300, where the
  terminal is the default console host (measured with the published 0.5.5 on 2026-12-09).

## Submission checklist (Partner Center)

1. Pricing and availability: free (base price 0 USD), all markets.
2. Properties: category Productivity, no personal data collected (no privacy policy
   URL), display mode PC, support URL and website.
3. Age ratings: IARC questionnaire, utility with no user-generated or online content.
4. Packages: upload `dist/pecofence-<version>-x64.msix`.
5. Store listings: all eleven app languages (en-US, zh-CN, zh-TW, ja, ko, de, fr, es,
   pt-BR, ru, it). Turkish, a language of the package since 0.5.6, and Polish, since 0.6.0,
   have a listing of text only: `tr.json` and `pl.json` in `docs/store/v2-i18n` hold their fields, and
   their screenshots, hero art and trailer are the English ones. Partner Center marks a language that a package newly
   declares as Incomplete and wants its whole listing before the submission can go
   (description, features, short description, seven keywords, the screenshots with their
   captions, the hero art, the trailer chosen from the uploaded videos with its thumbnail
   and title). A listing's text fields are read back after each Save: typed into a
   one-line box, Korean and Russian text lost spaces with the browser tool of 2026-12-10,
   and the box's value had to be set directly. Review the second revision at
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