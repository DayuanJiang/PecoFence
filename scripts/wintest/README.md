# Desktop tests on a Windows test box

These scripts run desktop tests of PecoFence (mouse, keyboard, screenshots, the real Windows
shell) from the Linux dev box on an EC2 Windows Server 2025 box, and print one pass/fail table.

```bash
scripts/wintest/build.sh                       # release build into target/wintest-bin (about 1 min)
scripts/wintest/run.sh scripts/wintest/tests/186-matrix.ps1 scripts/wintest/tests/186-search.ps1
scripts/wintest/unit.sh                        # unit tests in the desktop session (anchor tests too)
scripts/wintest/box.sh down ec2-2              # stop the box when the round is over
```

`run.sh` takes a box (`--box ec2-2`, default the first free one), copies the build and the files
in `--extra DIR` only when they changed, switches Windows' developer mode on for the run with
`--devmode` (and back as it was at the end), checks every steps file for parse errors and for
functions that a PowerShell alias would shadow, then runs one job per steps file in pf's desktop
session with a fresh `C:\pf\run` and fresh PecoFence data; what a job creates on pf's desktop is
removed when it ends (a job that times out leaves its files). Output:

```
== 186-matrix: 52 passed, 1 failed (4m10s)
   FAIL opened by double Ctrl, at once | Backspace | box='qza oneq'
   screenshots of the failures: .../186-matrix/shots/FAIL-*.png
== total: 52 passed, 1 failed
box ec2-2; lock wait 0s, box up 3s, files 6s (build same), jobs 250s
```

Each job folder has `results.tsv`, `job.log`, `logs/` (the app's log) and `shots/`. Look at
the screenshots of failed checks first; the others are for reports and visual checks.

## The whole suite

```bash
scripts/wintest/build.sh && scripts/wintest/build.sh --debug
scripts/wintest/installers.sh                  # old-setup.exe, new-setup.exe, portable.zip of a CI run
scripts/wintest/last-release.sh                # the last release's ZIP into target/wintest-shellext/last-release, for the steps that compare with it (menu-rows; suite.sh fetches it when it is missing)
scripts/wintest/suite.sh --installers <the folder it printed>          # about 25 min on three boxes
scripts/wintest/suite.sh --only 'tabs|rolled' --bin <older release>    # a few lines, another build
scripts/wintest/suite.sh --fleet 48                                    # the whole suite in 18 min on boxes made for this run
```

`suite.txt` lists every steps file once per part (a line: name, minutes, where, build, file,
run.sh options). `suite.sh` spreads the lines over the boxes (`--boxes ec2-2,ec2-3,ec2-4`, each
takes the longest job still waiting), runs the `vm` lines in a Hyper-V guest with `--vm`
(`--in-vm` sends the ec2 lines there too), skips the lines that need `--installers` without it
the `manual` ones and, without `--signed`, the `signed` ones (they install the setup edition, which
turns autostart on: wait for signed builds), and prints one table: passed and failed per job, the failures, what it
skipped. Run it as the background command. A new steps file gets a line in `suite.txt`.
With `--fleet N` the run launches N boxes from the image (see "The boxes"), uses them and
terminates them at the end; AWS bills them by the second, so more boxes cost about the same and
the run ends sooner (2026-12-01, 359 lines: 48 boxes 18 minutes and 6.50 USD, 24 boxes 28 minutes
and 5.10 USD; from about 60 boxes on the longest line, 10.6 minutes, sets the time). A line that
fails on a fleet box runs once more there at once and shows as `name~2` in the table. On fleet boxes `suite.sh` also passes `--var GuardStartMs=2000`: the guard's limit for PecoFence's own start is 1 s, and the first start on a box fresh from the image took 1.46 s once, since its disk fills from the image as it is read (give the same to `run.sh` on a box taken with `box.sh fleet`). The longest job comes first: by the seconds each line took in the last whole
run (`suite-seconds.txt`), or by the minutes in `suite.txt` for a line that is not in there yet.
After a whole run, refresh it: `cut -f1,3 <out>/times | sort > scripts/wintest/suite-seconds.txt`.
`installers.sh` downloads the build under test from a CI run (default: the latest green run on
main) and the release a user upgrades from (`--old v0.2.5`), and unpacks the CI build into
`bin/` for `--bin`.

## How much to test

Two sizes (the owner's rule, 2026-11-12). The whole suite is about 615 box-minutes (2026-12-01: 18
minutes with `--fleet 48`, 103 on six boxes), so it runs at a few fixed points; every other change gets the short pass.

**Short pass**: every change, one box, 15 minutes at most.

1. On the dev box: `python3 scripts/check.py`, with `--ui` after a change of the settings page.
2. `unit.sh`: all unit tests in the desktop session, about a minute.
3. The steps file written for the change, on main and on the branch (`run.sh --bin <a build of
   main>`): its new checks fail before and pass after.
4. The suite lines of the features the change touches: `suite.sh --only '^(name|name)$'`.

**Whole suite** (`suite.sh`): once, on the final commit, at these points only.

- Before a release is tagged.
- After a round of several branches is merged, on the merged result.
- For a change in code that every feature runs through, where no set of lines can be named: the
  message loop and command queue, the desktop anchor, the render stack, the layout engine, the
  configuration format.

The short pass is enough for a fix in one feature, for changes after a review (rerun the related
lines), for a failed job that was fixed (rerun it and the related lines), and for changes to
documentation or tests alone.

Sessions that wait for a whole suite share one run: the session that runs it next merges the
others' commits into a temporary test merge and sends each of them the failures in its area.

## Rules for test rounds

- **Make sure the end of `run.sh` reaches whoever waits for it.** It returns when every job is
  done or timed out (`--timeout`, default 900 s per job). In the main Claude Code session, run it
  as the background command itself (`run_in_background`): the completion notice arrives. In a
  subagent, run it in the foreground (Bash timeout 600000 ms) and keep one call under about
  9 minutes (split the steps files): a subagent that went idle is not woken when its background
  command ends (2026-11-06: two finished runs sat unread for 6 and 17 minutes). The main session
  should check its agents' last activity every 15 minutes. Never start a separate loop that
  waits for the output: when such a loop stalls, nobody notices the finished results.
- One `run.sh` per box at a time: a lock in `/tmp/pecofence-wintest/locks/<box>` keeps other runs
  (other sessions too) off the box until the run ends; a lock whose process is gone is taken over.
  For parallel rounds, make another box (`box.sh create ec2-3`).
- Put the checks that combine features first (every way of opening a window x every key), and
  read outcomes (window text, which file opened, `fence get`) rather than judging screenshots.
- **Name what you mean, not where it was.** The first-run fences, the scene tips, new buttons and
  the settings page move between builds; a point that was empty desktop on one build is a fence
  or a card on the next (10 of the 14 failures that were not PecoFence's fault in the 2026-11-08
  round). Ask the kit instead: `FreeSpot` / `DeskClick` / `ParkMouse` / `FreeRect` for empty
  desktop, `ItemPt` for an icon, `OcrFind` / `OcrClick` for a label on a release build's page,
  `ClearFences` before steps that build their own layout at fixed places. Keep literal points
  only for geometry the check is about (a drop 20 px above the taskbar, a fence the steps made).

## Writing steps

A steps file is plain PowerShell that `job.ps1` dot-sources after `lib.ps1`:

```powershell
Case 'note editor'
PfStart -Script @('sleep 9000', 'new-note 760 120', 'sleep 3600000')
$ed = WaitWin 'PecoFence.NoteEdit' 25
Check 'new-note opens the editor' ($ed -ne [IntPtr]::Zero) "editor=$ed"
```

- `Case 'name'` starts a group; `Check 'what' <bool> 'detail'` is one row of the table. A failed
  check saves `FAIL-NN.png`. An error in a top-level line becomes a failed check and the next
  line runs; an error inside a block (`if`, a function) skips the rest of that block, so keep
  steps flat, or give a function of steps its own `trap { PfTrap $_; continue }`.
- A long file can run in parts across calls: `run.sh --var Part=AB ...` sets `$Part = 'AB'`
  for the steps (`tests/holdout2-fixes.ps1` reads its part another way, from `--extra`).
- `PfStart` starts the build under test as a portable instance (own config, own log; `-Script`
  gives test-script lines, `-Lang`; `$env:` variables set before it reach the app; a Peek opens
  without its search box, unlike PecoFence's default: `$PeekBox = 1` or `--var PeekBox=1` keeps
  the box), `PfQuit`
  ends it like a sign-out, `Pf` / `PfJson` run `pecofence-cli` against it (`fence list`,
  `item list` and `rule list` print plain arrays), `PfFence`, `PfWaitLog`, `PfLogAll`,
  `PfLogErrors` (all logs of the job, also across restarts and of an installed copy).
- Input and windows: `[G]::Click/RClick/MoveTo/Type/Press/KeyDown/KeyUp/mouse_event`, `Chord`,
  `PeekKey`, `DoubleCtrl`, `TitleClick`, `WaitWin`, `Rect`, `Fg`, `[L]::Text/Cls/Tops/MoveWindow`,
  `[M]::BoxText()` (the Peek search box), `[QS]::Address/FileName/SetFileName` (file dialogs),
  `Explorers`, `UiaFind` (native windows only), `CloseWindows`, `CloseMenus`, `Shot`.
- More input and state (lib.ps1): `MDown`, `MUp`, `Glide`, `DragTo`, `Wheel`, `WheelAt`,
  `DoubleClick`, `ClientOrigin`, `NcHit`; popup menus `MenuWin`, `MenuRows`, `MenuTexts`,
  `MenuDupes`, `MenuPick`, `MenuClick`, `[Menu]::Items()`; windows `[W]::Tops/Buttons/Statics/
  IconsVisible/ToggleIcons/RootClassAt`, `WaitGoneWin`, `VisFences`; `[Anim]::Get/Set` (Windows
  animations); fence state at any moment `DumpScript` + `DumpOf` / `PfDump` (the test-script
  `dump` lines: rects, tab order, `tab_rects`, active tab, rolled), `FenceIds`, `FenceGet`;
  items `DeskFile`, `DeskLink`, `ItemFence`, `WaitItemFence`, `ItemPt` (by name, a fence sorted
  by name; This PC and the Recycle Bin first only when it is arranged like the desktop), `CellPt`
  and `IconCrop` (by index), `RClickItem`; rules `Rules`, `RuleById`, `WaitRule`; `StateText`
  (fences, rules, items, theme as lines to compare), `BinNames`, `RecycleDir`, `Snaps`;
  `PfFresh` (a first run again), `DumpVal` (any field of a dump line), `ShareLog`, `FeedbackInfo`
  (what the feedback form sends, from a `feedback-info` test-script line); `ClipFiles`,
  `ClipEffect`; `ShellMenuPoint` (Windows 11's own desktop menu too); `ProcTops`; `[Th]`: suspend
  a UI thread (a hang), end a process with an exit code (a crash's 0xC0000005), a layered
  window's alpha, how long a window takes to answer, Explorer's click-to-open, many Recycle Bin
  items at once.
- PowerShell 5.1 trap: a property of a plain array (`$list.fences` when the CLI printed an
  array) gives one `$null` per item, not nothing; filter for real items.
- The settings page (page.ps1) is a WebView2 page: UI Automation sees none of its content on the
  box. Use a debug build (`build.sh --debug`, then `run.sh --bin target/wintest-bin-debug`)
  started with `$env:PECOFENCE_WEBVIEW_ARGS = '--remote-debugging-port=9352'`: `PfSettings`
  opens it and connects, `Js` / `JsWait` evaluate in the page, `PageRect`, `PageClick`,
  `PageType`, `PagePick` (a `<select>` by keyboard), `PageToast`; `$PfDebugBuild` says which build
  runs. On a release build, click by coordinates measured on the debug build.
- Pictures of a change: `ShownStart x y w h`, the action, `ShownStop ms` give every picture Windows really
  showed (desktop duplication) in `[Px]::Frames`. A check that judges single pictures uses these:
  `[Px]::Burst` reads the screen again and again (BitBlt), each read makes Windows take over the change of
  the windows that is just being made, and pictures come out that nobody at the screen sees.
- Pixels (pixels.ps1): `[Px]::Grab/Ink/FirstInk/MaxInk/Marker/Diff/Burst/Track/Strip`, `Crop`,
  `GreyWallpaper`, `MeanRgb`, `ExplorerIconRgb` (Explorer's own icon of a file, a reference for
  thumbnails), `OcrText` / `ToastOcr` (Windows' OCR: toasts and a release build's settings page,
  which UI Automation cannot see).
- Virtual desktops (vdesk.ps1): `VdNew`, `VdClose`, `VdLeft`, `VdRight` (Win+Ctrl+D/F4/←/→),
  `VdOnlyOne` (every job starts with one desktop), `VdTwo a b` (two desktops named in Task View),
  `VdRename`, `TaskView`, `TaskViewPick n`, `VdIds`, `VdCurrent` (Windows 10 too), `VdName`,
  `VdState`; fences by title shown or hidden: `[VD]::Fence`, `FVis`, `VisText`; `FenceMenu`,
  `VdSubmenu`, `CloseAllMenus` (an open fence menu holds PecoFence: switches are followed when it
  closes), `CloseToast`, `ClearPfNotices` (drops PecoFence's notices still on screen or queued;
  every vd test calls it at the end). Explorer caches desktop names: rename in Task View, never in the registry.
  `tests/vd-*.ps1` use them; `vd-win10.ps1` is for the PF-Win10 guest (no Task View clicks).
- Z-order (zorder.ps1, dot-source `C:\pf\kit\zorder.ps1`): `[Zs]::Run` presses Win+<key> and
  records which of the fences, the desktop windows and the test's Notepad / Explorer windows are
  above which (as fast as EnumWindows allows, frames optional), `ZsStats` sums up how long the
  fences were covered, topmost or over a window; `tests/desktop-clicks-and-focus.ps1` uses it for Win+D.
- Windows' own desktop icons (deskicons.ps1, dot-source `C:\pf\kit\deskicons.ps1`): `[DeskIcons]::List()`
  (each icon's parsing name and place), `Place` (IFolderView::SelectAndPositionItems), `Spacing`,
  `Flags` / `SetFlags` (1 自动排列图标). Explorer snaps a placed icon to its grid a second or two later.
  A place set only with `Place` does not last: hiding and showing the icons (0x7402) or an Explorer
  restart can put the icon back in the columns. Make a user's own layout with real mouse drags
  (`DragTo` from the icon's centre), which last like a user's. After a scale change Explorer keeps
  the old scale's grid until it restarts. `tests/fb-free-place-import.ps1` shows all of it.
- The user's own copy (user.ps1): `Ipf` / `IpfJson` / `UserLog` for the installed copy (set
  `$script:CliExe` for a portable one), `StartUser`, `WaitNoPf`; `PfUseUser` makes the item and
  state helpers read that copy; setup and uninstall by their buttons (`Wizard`, `Uninstall`,
  `SilentSetup`, `SilentUninstall`, `ClickButton`, `SetupBoxes`), the tray (`TrayIconRect`,
  `TrayMenu`, `TrayPick`), `CloseNotice`. `tests/holdout-*.ps1` show all of them in use.
- The module guard (modguard.ps1): no code of another program runs inside `pecofence.exe`. The
  modules of every running `pecofence.exe` are listed after each start, at each check, at the end
  of each case, at each quit and at the end of the job, and the job fails on a module that is
  neither PecoFence's own (in its folder), nor Windows' own (under `%SystemRoot%` with a valid
  signature of Microsoft's; the path comes first), nor on the short list in the file (the
  WebView2 runtime, the graphics driver's libraries, the capture library of NVIDIA's overlay,
  Windows Defender, an input method registered with Windows). `pecofence-shell.exe` is not looked at: other programs' menu extensions and
  property pages belong there. The finding names the module, its company and signer, the check at
  which it was first seen and, where PecoFence's log has `shell extension loaded module=… by=…`,
  the operation; `logs/modules.tsv` of the job has every module that is neither PecoFence's nor
  Windows'. `run.sh --var ModGuard=0` switches it off; a steps file that brings such code in on
  purpose says why in `$PfAllowModules`.
- At the end of every job the app logs are checked for ERROR and panic lines (set
  `$PfAllowLogErrors = $true` when a test causes them on purpose); a job without any app log
  says so in `job.log` instead.
- Layout-independent points (lib.ps1): `FreeSpot [x] [y]` (bare desktop near a point, no fence,
  card, button or menu there or within 40 px), `DeskClick`, `ParkMouse`, `FreeRect W H [x] [y]`
  (an empty rectangle for a marquee), `ClearFences` (every fence but the inbox deleted);
  pixels.ps1: `OcrFind '^Label$' [x y w h]` (the centre of the words, anchored regex) and
  `OcrClick`.
- When a check fails, `job.log` gets a `FAIL NN context` line: the foreground window and every
  window above the fences (a popup, a terminal, a card), before anyone opens the screenshot.
- Windows Defender: a job whose build is gone at the start gets one failed row saying so, and
  every job ends with a `Windows Defender left the test files alone` row that names any detection
  of `C:\pf` files during the job. Its machine-learning verdicts (`Trojan:Win32/Bearfoos.A!ml`,
  `Behavior:Win32/Persistence.A!ml`) take unsigned builds away now and then, mostly in the
  Hyper-V guests. In a guest, run the CI build (`installers.sh` unpacks it into `<folder>/bin`
  for `--bin`): on 2026-11-08 Defender removed the dev-box build of main there mid-run and left
  the CI build of the same commit alone.
- Each job starts with fresh PecoFence data and ends Edge, Notepad and setup programs, but the
  desktop's files and an installed PecoFence stay: steps remove what they create and install.
- Files the steps need (installers, test programs) go in a folder given with `--extra`; on the box
  they are in `$PfExtra` (`C:\pf\extra`). Helper scripts of the kit itself are in `assets/`.
- Another program's shell extension inside PecoFence: `build.sh` also builds
  `tools/shellext-fault` into `target/wintest-shellext`, a menu handler and copy hook that writes
  every call to `calls.log` beside the DLL and faults in the entry point named in `fault.txt`
  (or, with `<entry> hang`, never returns from it), only inside pecofence.exe and its shell
  helper pecofence-shell.exe, where other programs' menu extensions and property sheet pages
  run. More switches (a slow call, a submenu that fills late, an entry it draws, a print to
  standard output, a message box) are in the header of `tools/shellext-fault/src/lib.rs`.
  `tests/shellext-fault.ps1` (`--extra target/wintest-shellext`)
  registers it for pf alone and removes it again; copy its `ExtRegister` / `ExtArm` for another
  test of that kind. `tests/shellhost-fault.ps1` has every entry point, crash and hang, by every
  way to a menu: PecoFence stays the same process in each.
- Real programs' extensions, for every release test: `tests/real-programs.sh <box> install` puts twelve
  real programs onto a box of your own (`box.sh fleet 1`; the list with versions and addresses is
  `assets/real-programs/installers.txt`, the Administrator's part `assets/real-programs/setup.ps1`),
  `... remove` takes them off again. `tests/real-programs.ps1` writes the icon menus of nine kinds
  of icon down row by row with every submenu, runs one entry of each program and reads the pages of
  属性; run it with the last release as `--bin` and with the build under test, and
  `real-programs-compare.py <old>/real-programs <new>/real-programs` lists every difference, program
  by program. `tests/real-programs-ops.ps1` does one operation at a time and has the module guard say
  which of them brings another program's code into `pecofence.exe`. Both are `manual` lines of the
  suite. Baidu Netdisk's download address answers the boxes with an empty file more often than not:
  the wrapper then fetches that installer on the dev box, copies it over and installs it alone.
- A packaged program's menu command (the kind Windows 11 programs register in their package,
  which Windows asks for its state in another way than a classic menu extension): the same DLL
  has one, `PF command test`, and `build.sh` puts its package manifest beside it
  (`tools/shellext-fault/package/AppxManifest.xml`). `tests/packaged-command.ps1` registers
  the folder as a loose package for pf (`Add-AppxPackage -Register`) and removes it again;
  `command.txt` beside the DLL says how the command answers (there, refuses the quick
  question, answers late). Registering a loose package needs developer mode, a machine setting
  pf may not change: run such steps with `run.sh --devmode` (`run-hyperv.sh --devmode` in a
  guest). Windows takes a new package's commands in over the next ten seconds or so; until
  then a menu can lack the row without the command having been asked.
- A file's open kept waiting, as an antivirus or a busy disk keeps it: `assets\hold-open.ps1` takes
  an exclusive oplock on the file and lets it go a given time after another program opened the
  file, so that open takes that long (`tests/device-held.ps1`: the program's own exe file, which
  Windows opens for every graphics device; `tests/first-text-held.ps1`: Windows' font fallback
  data; `tests/start-held.ps1`: a new shortcut or internet shortcut on the desktop and the
  wallpaper, which a start reads; a file on the desktop is held a few seconds after it was
  written, when Explorer has looked at it). The oplock is given only while nobody else has the file open. A file of Windows that many
  programs keep open is reached through a copy: `tests/first-text-held.sh` starts an
  Administrator's helper beside the job that points Windows at the copy and back. Such a helper
  runs from `C:\pf`, started by a command that does not name `C:\pf\kit\assets`: every job
  begins by ending the script hosts whose command line names a file of that folder (leftovers of
  earlier jobs).
- What a start reads from the disk through page faults: `hf-trace.sh <box> <bin dir> <out dir>
  <steps.ps1>` restarts the box, records the kernel's hard page faults with file names while the
  steps run as the first job, and prints which files pecofence.exe's threads read and how long
  each read waited (`hf-analyze.py`). A stall inside drawing or text code right after a start
  has no telling stack: the thread stands in ordinary code of d2d1, dwrite or d3d10warp while a
  page of it is read. The boxes run Windows Server, which reads nothing ahead for a program (no
  Prefetch), so such reads fall on the first use here; a PC with Windows 10 or 11 reads them at
  the program's start.
- An RDP session starts with Windows' client-area animations off, so PecoFence snaps where a
  normal desktop animates: switch them on in the steps when a test is about animation.
- pf's Explorer shows icons only, never thumbnails (IconsOnly=1): switch it off for a thumbnail
  test. The watchdog does not restart an instance started with `--test-script`: start the one a
  crash test kills without a script.

## Before/after animations

For a change a reviewer should see rather than read, record the same steps on the old build and on the
new one and compose them side by side:

- In the steps file: `. C:\pf\kit\rec.ps1`, then `RecStart 'U3-before' -X 200 -Y 100 -W 960 -H 540`
  (`-Fps 12` by default, up to about 30 on the EC2 boxes), `RecMark 'step text'` before every user step
  (the same marks in the same order on both builds), `RecMetric <number>` for values to chart (wait
  seconds, frame gap ms, MB), `RecStop`. Frames, pointer positions and button presses land in
  `shots/rec-<name>/`, which run.sh brings back.
- On the dev box: `uv run -q --with pillow python -I scripts/wintest/mkanim.py <spec.json>` writes
  `<out>.webm` and `<out>-sheet.jpg` (the spec format is in the script's header): the old build left
  with a red label, the new one right with a green one, a step caption, the pointer drawn in, a timer
  per side, highlight boxes, an optional metric chart, steps over 5 s fast-forwarded on both sides, and
  a result banner per side at the end. It uses Playwright's ffmpeg build (VP9) and the WenQuanYi font.
- Keep one idea per animation, 2 to 4 steps, about 20 s, plain words of what the user does and sees.
  Screen grabs load the box: timing effects (frame gaps, drag lag) look smaller while recording, so
  show them with a metric and slow motion, and check the sheet before using the animation.

## UAC prompts

A UAC prompt shows on the secure desktop, where no program in pf's session can click or press
a key, and pf is a standard user. `uac.sh` covers both for steps that start a program as
administrator (`tests/265-run-as-admin.ps1`):

```bash
scripts/wintest/uac.sh admin-on ec2-2      # pf an administrator whom UAC does not ask, signed in again
scripts/wintest/uac.sh approval-on ec2-2   # pf an administrator whom UAC asks (the prompt with Yes and No)
scripts/wintest/uac.sh admin-off ec2-2     # back to a standard user: always put it back
scripts/wintest/uac.sh answer ec2-2 Escape & # presses the key at each prompt the steps announce
```

`answer` sends the key through the RDP client's X display (xdotool), the one way into the secure
desktop; the steps write `C:\pf\run\uac-wait-<name>.txt` right before the action that asks
(the key comes 4 s later), or `uac-now-<name>.txt` once the prompt is up (the key comes at
once). For `uac-end-<name>.txt` it ends consent.exe as Administrator: a prompt that waits
minimized in the taskbar gets no key, and pf may not end it. A `uac` line of `suite.txt` gets
`uac.sh answer <box> Escape` beside its run.

Where a prompt is can be read from pf's session (`tests/284-uac-prompt.ps1`): while it has the
screen, pf cannot open the input desktop (`OpenInputDesktop` fails with error 5); while it
waits, consent.exe has a minimized window on pf's own desktop, its taskbar button. pf's own
prompt (a standard user is asked for an administrator's password) is placed as an
administrator's is, so the box needs no other state for it.

## Memory on the home PC (before every release)

```bash
scripts/wintest/pc-memory.sh <last release dir> <candidate dir> [--minutes 30] [--order a,b,a,b]
```

Runs both builds in turn on the home PC (`ssh win`: its GPU and 4K monitor) as a portable test
instance with a copy of the user's configuration (their fences, Liquid Glass and the 电脑状态 fence;
autostart, hotkeys, hooks, the tray icon, update checks, usage uploads and icon hiding off) plus a
clock with seconds, rolls a fence up and down every five minutes, samples every 30 s and prints
median and maximum per build of what Task Manager shows for the PecoFence group (with the
processes it started), the private commit, GPU memory, threads, handles and CPU per idle minute.
The test fences show on the user's desktop for the whole run (about 2 hours by default): run it
when the user is away, as the background command. The PC must be signed in; it must not sleep.
Start builds of the same toolchain (two release zips, or two `build.sh` builds): a cross-built
exe and a CI exe differ in more than the change.

## Hyper-V guests on the home PC (Windows 11 and Windows 10)

```bash
scripts/wintest/hyperv/run-hyperv.sh --vm PF-Win11-2 scripts/wintest/tests/186-search.ps1
scripts/wintest/hyperv/run-hyperv.sh --vm PF-Win10 --extra <dir> scripts/wintest/tests/186-install.ps1
```

`run-hyperv.sh` runs the same steps files in a Hyper-V guest of the Windows PC (`ssh win`, or
`WINTEST_HV_SSH`) for what a Server 2025 box cannot show: Windows 11's own shell and Windows 10.
It copies the kit, the build and `--extra` to a folder of its own under the PC's `%TEMP%`, starts
`hyperv/guest-run.ps1` there outside the ssh session (so a dropped connection does not end the
run), waits for it and prints the same table as `run.sh`. Run it as the background command itself.
pf's password in the guests is `WINTEST_HV_PASSWORD` in the private `config.sh` (below): `run-hyperv.sh`
puts it into a file of the run's folder on the PC, which the guest runner reads once and removes;
`hyperv/signout-watch.ps1` takes it on standard input.
The guest runner:

- needs the guest Off with no checkpoint (another session's checkpoint means it is in use);
- takes a checkpoint, sets the guest's video to 1600x900 (`Set-VMVideo`; the steps expect the EC2
  box's size), boots it and waits for pf's desktop;
- points the guest's PFJob task at a hidden launcher with normal priority, turns Spotlight off and
  removes the Store Notepad, which restores earlier jobs' tabs and shows "Cannot find" boxes over
  the Open dialog (`--keep-notepad` keeps it); with `--elevated` PFJob runs with pf's full
  administrator token, so the app, its CLI and the steps run as administrator (a report from a
  user who starts PecoFence that way; a job cannot elevate by itself, the guest's UAC asks on
  the secure desktop);
- runs one PFJob job per steps file, with the kit's `ctl.ps1 reset` before each, and packs
  `C:\pf\run` as `run.sh` does;
- between two steps files takes `@restart`, a cold boot (the guest shut down and started again;
  the job after it is started by pf's sign-in itself, a logon trigger of PFJob, as a program
  that starts with Windows is: PowerShell Direct answers only half a minute later), and
  `@signin`, pf's password typed at the sign-in screen through Hyper-V's keyboard after steps
  that ended with `shutdown /l` (`tests/signout-icons.ps1`, `tests/cold-boot-first.ps1`); steps
  that restart the guest themselves (`shutdown /r /t 0`) need neither;
- with `--scale 150` sets the scale of pf's desktop before the first job (a restart), with
  `--uac` presses Esc at every UAC prompt the steps announce, as `uac.sh answer` does on a box
  (the suite's `uac` lines);
- turns Windows Security's and OneDrive's notices off for pf and ends OneDrive (a guest restored
  from a checkpoint says "Update virus protection", OneDrive "Turn On Windows Backup" a few
  minutes after a start, both over the corner where the steps read PecoFence's notices, and
  their window closes the taskbar's flyout of hidden icons before a click on PecoFence's icon
  lands); between jobs it also ends Task Manager, which runs elevated there (pf is an
  administrator) and which the steps that started it cannot close;
- takes the age limit off pf's password when no PowerShell Direct session comes (it expires 42
  days after it was set, and the guest then stops at the sign-in screen): `Copy-VMFile`, which
  needs no account, puts a start-up script of the local Group Policy there, two restarts, about
  a minute; the checkpoint restore undoes it and the guest's disk stays as it was;
- turns the guest off, restores the checkpoint and the video settings and deletes the checkpoint.

All steps files take about 30 minutes in one guest; a Win11 and a Win10 guest can run at the same
time (keep at most four guests running across sessions). Where the guests differ from the EC2 box:
they are no Remote Desktop session (the feedback form's "remote desktop" fact), pf is an
administrator there (no UAC prompt for the Public Desktop), and Windows 10 keeps the tray icon in
the overflow window, which `TrayPick` does not open yet (the three tray checks of `explorer-icons`
fail there for that). A guest has OneDrive: its `FileSyncShell64.dll` comes into `pecofence.exe`
with Windows' folder dialog, which the module guard reports (`plugin-question-looks`). Windows 10 also reports the desktop
coming to the front late or not at all now and then: a step that clicks the desktop and acts at
once can see that.

## The boxes

`box.sh create <name>` launches a box from Amazon's newest base image (see the updates below) with `~/.config/pecofence-wintest/userdata.ps1` (OpenSSH
for the dev box key, a standard user `pf` that signs in by itself, the `PFJob` task, WebView2,
Chinese fonts, Windows Update off); it is ready about 20 minutes later. Begin the name with `ec2-`:
`suite.sh --boxes` refuses any other name, because it would send that box's lines to
`run-hyperv.sh`, which means to the maintainer's own PC. `box.sh up` starts a
stopped box and keeps an RDP session for pf open from a virtual X server, so pf's desktop is
1600x900 (`WINTEST_SIZE`); `box.sh down` stops both. `WINTEST_RDP_ARGS` adds options to the RDP
client of the link that an `up` or a `fleet` starts: with `/sound:sys:fake` pf's session has an
audio device (Remote Audio, played nowhere), which real music players need (without one a remote
session has no audio endpoint, whatever is installed on the box: foobar2000 answers a play with
"Element not found"). pf's Chinese input method hangs on a box
now and then (every key waits 10 s and arrives as a plain letter, in Notepad too; the setup
check of `tests/peek-chinese-input.ps1` says so): `box.sh ime-reset <name>` ends its two
processes, which pf cannot do, and Windows starts them again.

Boxes for one run come from an image. `box.sh image <name>` stops a ready box (with Everything
1.4 installed, see `smart.ps1`) and makes an image of it, about 15 minutes, and writes
`WINTEST_IMAGE` into `config.sh`. `box.sh fleet <n>` launches n boxes from it, waits until pf's
desktop is there on each (a minute and a half), reads the programs' files ahead (`warm.ps1`, 4
minutes) while Windows' queue of .NET native images is compiled (`ngen.ps1`, see below), and prints their names, `ec2-` plus the end of the instance id; `box.sh drop <name> ...`
terminates them. A fleet box that nobody drops
turns itself off 3 hours after its launch (`WINTEST_FLEET_HOURS`), and that terminates it. A
session that wants a box of its own for a round takes one this way (`box.sh fleet 1`) and drops
it at the end. Make a new image after the user data or the programs on the boxes change, and
deregister the one before (`box.sh image` prints the command). A new box's disk is filled from
the image as it is read, about 65 MB/s, which made the first start of every program slow and 19
of 359 lines fail the first time on 48 boxes; with the files read ahead it was 10, as on boxes
that had been stopped. `dialog-jump-old` still fails the first time on every fleet box (its
property sheet comes late) and passes the second time.

A box keeps the versions of its image for a whole run. At its first call after each start of a box,
`box.sh up` switches Edge's updater and Windows' automatic update off (`boot.ps1`: the updater's two
scheduled tasks and two services, and the policies for Windows Update and for the Store's apps) and has
Windows Defender take its security intelligence update, before the first job (from Microsoft's server
directly: those policies refuse Windows Update at every later start of the box; asked again while an
update that Defender started by itself is running). Defender's "block at
first sight" is switched off with them: with it a file Defender's cloud has not seen can wait up to
10 s for the cloud at its first run, under Windows Security's notice "Security scan required" in the
corner of the screen, where the checks look (it covered the window under test in four jobs on
2026-12-07, on standing boxes). Left to itself a box
just launched replaces Edge and the WebView2 runtime four to seven minutes after its start and installs
Windows components for a quarter of an hour, in the middle of the lines. Windows' Automatic Maintenance
is switched off with them (`MaintenanceDisabled` = 1): on a box fresh from the image it starts some
twenty tasks 14 minutes after the sign-in and again after 26 to 33 minutes, one of them holds a registry
hive for about 0.7 s and the disk is busy with the rest, and a job that ran just then failed its last
check, the UI thread's answer within 300 ms (two lines of 502 in the whole suite of 2026-12-16).
`up`'s line "updates: off (...)" ends with "Automatic Maintenance off". Two things follow:

- The WebView2 runtime under test is the image's. `box.sh webview <name>` prints it and its age
  ("WebView2 runtime 158.0.4370.45, built 2026-11-25, 12 days ago"). Before a release, and whenever it
  is weeks old, make the image again with the current one: on a box of your own (`box.sh fleet 1`),
  `WINTEST_UPDATES=on scripts/wintest/box.sh up <name>` puts the updaters back,
  `box.sh ssh <name> "Get-ScheduledTask -TaskName 'MicrosoftEdgeUpdateTaskMachineUA*' | Start-ScheduledTask"`
  starts Edge's; when `box.sh webview <name>` shows the new version and no longer says that the updater
  is installing (three to six minutes: it replaces Edge as well), `box.sh image <name>`.
- The release test's install pass runs with Windows' own behaviour, updates on, since that is what a
  person's PC does: `WINTEST_UPDATES=on scripts/wintest/suite.sh --installers <folder> --fleet 3`.
  With `WINTEST_UPDATES=on`, `up` leaves the updaters and Defender's block at first sight as Windows has
  them, and switches them on again on a box that had them off.
- Windows' security updates come only with `box.sh patch <name>`: a box with Windows Update off takes
  none by itself, and the company's own patch runs fail on it too (a search ends with 0x80240438; on
  2026-12-11 a security notice named two updates that no box had). After Microsoft's update day of each
  month, before a release test, and when a notice names an update: `box.sh fleet 1`,
  `box.sh patch <name>`, `box.sh image <name>`, and `box.sh patch <name>` for every standing box.
  `patch` puts the updaters back, installs what Windows Update offers as SYSTEM (`patch.ps1`: the
  installer refuses an ssh session), restarts the box and goes on until nothing is offered; it writes
  the tag `Patched` on the instance. A .NET update leaves the native images of the framework's own
  assemblies for Windows to compile in a later idle hour; an image made before that hour gives every box
  the invalid ones, and each .NET program there, Windows PowerShell among them, starts without native
  images (2026-12-15, image of 2026-12-12: 1.4 to 2.0 s for a start of powershell.exe that takes 0.2 s;
  a script fence's run then passes the second after which its footer says that it runs, and a stand-in
  server in PowerShell is late: o2-tools D1 and plugin-migrate failed on every new box). So `patch` ends
  with `ngen.ps1` (ngen.exe executeQueuedItems for both frameworks), and `fleet` runs it on every box
  beside `warm.ps1`: about 330 s on a new box from such an image (a fleet was ready after 491 to 495 s
  for 385 s), no time when nothing waits; `fleet` prints what each box compiled. `fleet` refuses an image older than 35 days
  (`WINTEST_OLD_IMAGE=1` for the box that makes the new one), and also one made before Microsoft's
  last update day (the second Tuesday of a month, 18:00 UTC) once that day is more than 3 days ago, so
  that no box runs for weeks without a month's security updates (`update-day.sh`, tested by
  `update-day-test.sh`).
- The same rule holds for every box at every `up`, and so at every job (`run.sh` begins with `up`):
  a box has the updates of its `Patched` tag, or without the tag those of its image. A box of
  `box.sh create` is made from Amazon's newest base image of its Windows: `WINTEST_AMI` in
  `config.sh` is Amazon's parameter for it, in the form `run-instances` takes
  (`resolve:ssm:/aws/service/ami-windows-latest/Windows_Server-2025-English-Full-Base`; an image id
  there is a fixed image), and `create` prints the image it took. Amazon publishes these images a
  few days after each update day. When even the newest lacked the update day at the box's launch, the
  box's first `up` installs Windows' updates before any job (`box.sh patch`, about 40 minutes). A box
  that was current once and stood, up or stopped, over an update day is refused from the fourth day
  after it until `box.sh patch <name>` ran ("its Windows has the updates of ..., before Microsoft's
  update day of ...").
- What fails on a new Server 2022 box (`box.sh create` with its image) without a fault of the program:
  for an hour after pf's first sign-in Windows accepts no notifications (`SHQueryUserNotificationState`
  answers 6, quiet time), so no rating or update card comes (`cards-rating`, `card-ink`). The what's-new
  card offers the Windows 11 menus and never shows there (`cards-whats-new`, the part W of `card-ink`,
  three checks of `cards-rating`). `owner-notices` needs Everything installed and Windows 11's registry
  entry for the notices, `smart-editor-A` and `-B` need Everything. `browser-silent` looks for the
  tooltip of a program's icon that this desktop does not have ("a fence shows its tooltip again", 8
  checks), and `showdesk-settings` (parts A and B) is made for the raised desktop of Windows 11.

Private settings live outside the repo in `~/.config/pecofence-wintest/`: `config.sh` (pf's
password on the boxes `WINTEST_PF_PASSWORD` and in the Hyper-V guests `WINTEST_HV_PASSWORD`, AMI,
subnet, security group, `WINTEST_IMAGE`, `WINTEST_TAGS` for more tags on what a
launch makes), `boxes` (`name instance-id private-ip` per line), the ssh key `pfwin` and
`known_hosts`.

What a Server 2025 box does not cover: Windows 10, Windows 11 only shell features, a GPU (Fluent
corners), several monitors. Those still need the Hyper-V guests on the home PC.
