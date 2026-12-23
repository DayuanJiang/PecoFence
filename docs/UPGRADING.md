# Upgrading to PecoFence

PecoFence is the new name of this project. The executable is now `pecofence.exe`,
with `pecofence-watchdog.exe` and `pecofence-shell.exe` beside it.

## Existing installations

Exit the older openFence application before starting PecoFence. Both names share
a compatibility instance lock so two versions cannot manage the same desktop at once.

New installations save configuration in `%APPDATA%\PecoFence`. If that location
has no configuration or backups and `%APPDATA%\OpenFence` contains an existing
installation, PecoFence continues using the old directory **in place**. Nothing
is copied or rewritten simply to change the product name. Existing PecoFence data
always takes priority.

This preserves fence layouts, rules, language preferences, snapshots and backups.
Filenames and custom fence/rule names are not renamed. Portable mode continues
using the `config` directory beside the executable.

New logs and WebView2 profiles use `%LOCALAPPDATA%\PecoFence`. An outstanding
desktop-icon recovery marker from the older name is recognized.

## Upgrading from 0.4.0: tools become plugins

From 0.5.0 the tools come from the plugin store (Settings › 小工具 › 插件). At the first start of
0.5.0 PecoFence installs, in the background and without the install warning, the plugins of the
tools you have, and moves each tool fence to its plugin once that plugin is installed and checked:
note fences to 便签, clocks to 时钟, and script fences that still run an example of 0.3.0 to 0.4.0
nobody edited to 天气, GitHub 仓库动态 or 电脑状态. Until then, and as long as the store cannot be
reached, the fences stay as they were and keep working. The fences keep their place, size, looks
and name; the text of a note stays where it always was (`notes` in `config.json`). Before the first
fence moves, PecoFence saves the snapshot 「升级为插件之前」 (Settings › 布局与备份): restoring it
brings the tools back as they were, until the configuration comes in again at the next start.
Script fences of your own, and examples you edited, stay script fences (「用自己的脚本」). They are
deprecated since 0.5.7: they keep running as they are, and you have nothing to do.

Plugins and their data live in the configuration folder: `plugins\<id>\<version>\` and
`plugins-data\<id>\`. The ZIP edition keeps them in its `config` folder beside the executable.
Up to 0.5.5 the Store edition kept them, like its configuration, in its package's own copy of
AppData (`%LOCALAPPDATA%\Packages\<package>\LocalCache\Roaming\PecoFence`), which Windows removes
with the Store app. From 0.5.6 it keeps them in `%APPDATA%\PecoFence` like the
installer's copy (see "The Microsoft Store edition and the installer share one folder" below). A web
plugin's browser data is under `LocalCache\Local\PecoFence\WebView2Profiles` in the package folder.
Web plugins need WebView2 152 or newer.

## Switching between the ZIP and the installer

Releases offer `pecofence-v<version>-x64-portable.zip` and
`pecofence-v<version>-x64-setup.exe`, with the same program inside. Both keep
settings in `%APPDATA%\PecoFence`, so switching keeps your fences, rules and
settings. Exit PecoFence from its tray menu first.

- **ZIP to installer:** run the setup EXE. It can install into the folder you
  extracted the ZIP into and replaces the program files there. If you install
  somewhere else, you can delete the old ZIP folder afterwards.
- **Installer to ZIP:** uninstall through Windows Settings (your data is kept),
  then extract the ZIP and run `pecofence.exe`.
- If you started the ZIP with `--portable`, its configuration is in the `config`
  folder beside the executable, which other copies do not read. From 0.5.6 the
  installer's copy, the Store edition and a ZIP started without `--portable` find
  it at their first start, when the portable copy was the last PecoFence that ran or
  the startup entry starts it: a card in the corner, 「找到了你之前的布局」, names the
  folder, and 「接着用」 brings the layout over. Later, or with an earlier version, use
  **Export or import configuration** in Settings to carry it over.

### The Microsoft Store edition and the installer share one folder

From 0.5.6 the Store edition reads and writes `%APPDATA%\PecoFence`,
the folder of the installer's copy and of the ZIP. A change between these editions, in
either direction, keeps the fences, rules, snapshots, plugins and settings, and two of
them installed side by side show one layout (they cannot run at the same time).
Uninstalling the Store app leaves this folder, as uninstalling the installer's copy does.

Up to 0.5.5 the Store edition kept its configuration in its package folder
(`%LOCALAPPDATA%\Packages\DayuanJiang.PecoFence_0bme5nfnaj27p\LocalCache\Roaming\PecoFence`)
whenever no `%APPDATA%\PecoFence` existed at its first start. At the first start after
the update:

- That folder gets the name `PecoFence.before-shared` in the same place, its files are
  copied to `%APPDATA%\PecoFence`, and every file is compared with its copy. PecoFence
  never removes or changes the folder under its other name: it holds everything as it
  was before the update. Windows removes it together with the package folder when the
  Store app is uninstalled.
- When `%APPDATA%\PecoFence` already holds a layout of your own (you used the installer's
  copy or the ZIP as well), the layout that was saved last shows, and the card
  「找到了你之前的布局」 asks once about the other one; it says which one is on screen.
  - The layout of `%APPDATA%\PecoFence` was saved last: nothing is copied. 「接着用」 brings
    the Store edition's earlier layout over as described under "What 「接着用」 does": the
    layout that was on screen becomes the snapshot 「导入配置前」, the daily backups of
    `%APPDATA%\PecoFence` stay, and the Store edition's earlier backups stay in the folder
    `PecoFence.before-shared`. 「不用」, × or 30 seconds without an answer keep what is on
    screen, and the Store edition's earlier fences are saved, with the icons put into them,
    as the snapshot 「微软商店版原来的布局」 (Settings › 布局与备份); its rules, settings and
    plugins stay in the folder `PecoFence.before-shared`.
  - The Store edition's own layout was saved last: it is taken over before the first fence
    shows. The config.json that was in `%APPDATA%\PecoFence` is copied to
    `%APPDATA%\PecoFence\before-shared\config.json` first, and its fences become the
    snapshot 「导入配置前」; the daily backups there stay. 「接着用」 on the card brings
    that layout back whole (fences, rules, settings), and the Store edition's becomes a
    snapshot 「导入配置前」 in turn. 「不用」, × or 30 seconds leave everything as it is.
- When the folder cannot get its other name (another program holds one of its files open),
  when `%APPDATA%\PecoFence` cannot be written or a file cannot be copied, the Store
  edition goes on with its own folder as before and tries again at the next start. The log
  (`shared folder: …`) names the step that failed.

A Store edition that has not been updated yet still keeps its layout in the package
folder: the installer's copy of 0.5.6 or later finds it at its first start, while the
Store app is installed on drive C:, and shows the card. A Store edition installed on
another drive keeps its own folder also after the update.

### From a copy that was started without APPDATA (0.5.5 and before)

Up to 0.5.5, PecoFence started by a program that handed it an environment without the
`APPDATA` variable kept its configuration in `%TEMP%\PecoFence`. From 0.5.6 such a start
reads `%APPDATA%\PecoFence` like every other, so its first start there shows the three
fences of a new installation. That first start finds the layout in `%TEMP%\PecoFence` and
shows the same card, which says that an earlier version kept this layout in the temporary
folder. 「接着用」 brings it to `%APPDATA%\PecoFence`; the folder in `%TEMP%` stays as it is,
until a disk clean-up empties it.

### What 「接着用」 does

It copies into `%APPDATA%\PecoFence`: the daily backups (`backups`), the plugins
with their data and cached views (`plugins`, `plugins-data`, `plugins-host`), the
script fences' data (`scripts-data`), the theme files (`themes`) and the record of
the cards already shown (`notices.json`); and it reads the earlier `config.json`
the way an import does. The fences, tabs, rules, snapshots and settings show at
once. The folder it came from stays as it is, so the other copy still starts with
its own layout; from then on the two no longer follow each other. The three fences
of the first start are kept as the snapshot 「导入配置前」. Whether this copy starts
with Windows and whether it sends usage statistics do not change. 「不用」, × or
30 seconds without an answer copy nothing; the card does not come a second time.
The other way round (a `--portable` copy taking the layout of `%APPDATA%\PecoFence`)
there is no card: export and import.

## Going back to 0.1.3 or earlier

Versions after 0.1.3 know a monitor by its model and connection. 0.1.3 and
earlier do not, so with a configuration a newer version has saved they show no
fences. Nothing is lost: the fences come back as soon as the newer version runs
again. To stay on the older version, restore a daily backup from before the
upgrade in Settings → 布局与备份 (the files are in the `backups` folder next to
`config.json`).

## Going back to 0.2.3 from 0.2.4

0.2.3 reads a configuration 0.2.4 has saved, but it does not know the options
0.2.4 added, and its first save drops them: 像桌面一样排列, icon spacing between
the presets, 图标对齐 居中, 文件夹优先, 向上展开, 为空时自动隐藏 on other
fences, opening folders inside a fence, the custom theme, the temporary Windows
desktop shortcut and keeping the Windows icons hidden on exit. They are off when
you come back to 0.2.4.

- The 「桌面」 fence arranged like the desktop and an empty fence that hid itself
  show in 0.2.3 as ordinary fences at their saved place, and 0.2.3 moves fences
  that then overlap them. A fence that opened upward shows its title row at the
  top of its rect.
- Icons in fences with hidden labels show squeezed labels; a default icon size
  other than 32, 48, 64 or 96 makes 0.2.3's `pecofence-cli settings set` fail
  until it is set back to one of those.
- With 「退出 PecoFence 时保持 Windows 桌面图标隐藏」 on, the desktop shows no
  icons while 0.2.3 is not running: turn it off before going back, or choose
  View → Show desktop icons on the desktop.

To get everything back when you return to 0.2.4, restore the daily backup from
before the downgrade in Settings → 布局与备份 (the files are in the `backups`
folder next to `config.json`), or save a snapshot before going back.

## Going back to 0.2.5

0.2.5 reads a configuration a later version has saved, but it does not know the
小工具 (tools) added after it. It shows note, clock and script fences as empty
ordinary fences at their place, and its first save drops what belongs to the tools:

- the text of every note, and which script each script fence runs and how often
  (the script files themselves stay where they are);
- the 小工具 switch on the 小工具 page; on the 速览与搜索 page, 对话框跳转,
  速览搜索也找整台电脑（Everything） and 双击 Ctrl as Peek's shortcut; and the search
  history that puts what you opened from the Peek search box higher in the list.

The fences stay as ordinary fences, in the snapshots too, so restoring a snapshot
does not bring the tools back. The daily backups still have them: when you return
to the later version, restore the daily backup from before the downgrade in
Settings → 布局与备份 (the files are in the `backups` folder next to `config.json`).
That folder keeps the last seven backups and 0.2.5 adds one for each day it saves,
so restore within a week.

A daily backup is made at the first save of the day, so it does not have what you
changed later that day: a note written on the day you go back is in no daily
backup. Before going back, export the configuration with 导出 / 导入配置文件 and
import that file when you return (an import keeps 脚本栅栏 off until you turn it on
again); such a file also does not age out. Without an export, the text may still be
in `config.bak` next to `config.json` while 0.2.5 has saved only once: copy that
file somewhere else before you start the later version again (its first save
replaces `config.bak`), then import the copy.

## Going back to 0.3.1

0.3.1 reads a configuration 0.3.2 has saved, but it does not know what 0.3.2 added, and
its first save drops it:

- A 智能栅栏 shows as an empty ordinary fence at its place, and its search is dropped.
  Back in 0.3.2 it stays an ordinary fence.
- Fences set to show on one virtual desktop show on every desktop, and which desktop
  they belong to is dropped, together with the switch 每个虚拟桌面各用一套栅栏.
- 自由摆放 on the 「桌面」 fence is off, and the places of its icons are dropped.

0.3.1 keeps no copy of the newer file (only later versions do, see below). To get these
back when you return to 0.3.2, restore the daily backup from before the downgrade in
Settings → 布局与备份, or export the configuration with 导出 / 导入配置文件 before going
back and import that file when you return.

## Going back to 0.3.3

0.3.3 reads a configuration a later version has saved, but it does not know the fence
options added after it, and its first save drops them:

- A fence whose 图标对齐 is 右对齐 shows left-aligned.
- 鼠标移入时保持透明 is off: a fully transparent fence shows its glass under the pointer.
- 0.3.3 always shows the tray icon and forgets 显示托盘图标: a hidden icon is back and stays when
  you return to the later version. Hide it again in Settings › 常规.
- 0.3.3 sends no usage statistics and forgets the switch 「帮助改进 PecoFence」: if you had turned it
  off, it is on again when you return to the later version. Turn it off again in Settings › 关于.

When you return to the later version, set them again, or restore the copy 0.3.3 kept of
the newer file (see the next section).

## Going back to 0.4.0

0.4.0 does not know plugins. A plugin fence shows there as a script fence whose script cannot be
found, and its settings and data are not used. The snapshot 「升级为插件之前」, which 0.5.0 saved
before it moved the first tool fence, holds the notes, clocks and example script fences as they were.

## Going back to 0.5.0

0.5.0 does not know two options of later versions, and its first save drops them:

- A fence whose 显示标题栏 is 不显示 shows its title row as with 跟随常规设置.
- 字体 is gone: the fences show the theme's or Windows' fonts again.
- A plugin of interface 3 (one that declares the screen, the pointer, the focus, the camera, the
  microphone, the location, WebRTC, any files, scripts to start or a shortcut of its own, or is
  larger than 0.5.0 allows) does not run there: 0.5.0 takes it for a plugin that needs a newer
  PecoFence. Its settings and data stay, and it runs again once a version that knows it is back.

## Going back to 0.5.1

0.5.1 and earlier do not know the ready-made themes of 主题风格 (纯色, 磨砂玻璃, 暖色, 夜蓝).
With one of them chosen, the fences show Fluent or Liquid Glass there, and Settings › 主题风格
says the theme file has an error: choose a style there. The choice comes back with the later
version unless it was changed meanwhile.

0.5.1 does not know 动态壁纸实时渲染 either: its first save drops the switch and 实时帧率, so
both are back at their defaults (off, 30) when you return to the later version. The backup copy
that 0.5.1 keeps of the later version's configuration still has them.

## Going back to 0.5.3

0.5.3 opens the configuration a later version saved with everything in it. It does not know
菜单样式, and its first save drops the choice. When you return to the later version, the fence
menu and the tray menu are in that version's default look again: the Windows 11 look in 0.5.4,
紧凑 in every version after it. The backup copy that 0.5.3 keeps of the later version's
configuration (`backups\<date>-<later version>.json`, such as `2026-12-05-0.5.5.json`) still has
the choice: restore it in Settings → 布局与备份, or choose again.

A fence whose 显示标题栏 is 不显示 has the empty place of its title row again in 0.5.3: its icons
stand 36 pixels lower there (at 100 %). They are back at the top edge with the later version.

## Going back to 0.5.4

菜单样式 is 「Windows 11」 by default in 0.5.4 and 「紧凑」 in every version after it. 0.5.4 knows
both, so the menus look there as they did in the later version. 0.5.4 wrote 「Windows 11」 into
every configuration at its first save, whether or not it was chosen, so a later version reads
「Windows 11」 in a configuration that 0.5.4 saved as 「紧凑」, once: what is chosen after that
holds over every later update. A return to 0.5.4 makes the configuration one that 0.5.4 saved
again: if you had chosen 「Windows 11」, choose it once more when you are back in the later
version (Settings › 常规 › 外观 › 菜单样式), or restore the backup copy that 0.5.4 kept of the
later version's configuration (Settings → 布局与备份). The log says at every start where the
value came from (`menu style at start`: `source=Default`, `MigratedOnce` or `Chosen`).

0.5.4 can end at a right-click on an icon (its watchdog starts it again): the fault that 0.5.5
removes is back while 0.5.4 runs. Nothing else of the later version is lost there: 0.5.4 opens
its configuration with everything in it.

## Going back to 0.5.5

Local plugins (Settings › 小工具 › 加载本地插件…) come with 0.5.6. 0.5.5 and earlier do not run
them: their fences stay where they are and say 这个插件还没有安装. Such a version also saves
`config.json` without the part `plugins`, where the later version keeps which folders are local
plugins. Back in the later version the fences are still there and still empty: load each plugin
once more with 加载本地插件… (the same folder) and answer the question. Its fences, their
settings and what it saved (`plugins-data\<id>`) are kept through the trip.

A web plugin that plays the files of a picked folder, internet radios, or takes the keyboard's
media keys (`pf.folder.url`, `pf.folder.pickFile`, the permissions `streams` and `mediakeys`, a
`network` host written `*.example.com`) needs 0.5.6 or later and says so in
`minPecoFence`. 0.5.5 and earlier do not install such a plugin from the store (需要更新 PecoFence).
One that is already installed stays, and 0.5.5 starts its page without those calls: a file of a
folder does not play, a radio is refused, the media keys stay with the other programs. A plugin
whose `network` names a `*.` host does not start at all there. Nothing of it is lost: back in the
later version it works as before, with the folders that were picked.

This also applies to offline image previews: a page that shows local pictures with
`pf.folder.url` shows none in 0.5.5. A plugin that saves the picture's path and asks for a fresh
address when its page opens again has them back in the later version. See
[网页插件预览本地图片](FEATURES.md#网页插件预览本地图片) for the folder grant of each fence and the
kinds of files.

0.5.6 has a fourth program, `pecofence-shell.exe` ("PecoFence helper" in Task Manager), in which
other programs' right-click menu entries and property pages run and which shows Windows' file
dialogs. 0.5.5 and earlier do not use it: they build
those menus inside PecoFence again, and a ZIP copy that goes back may keep the file, which does
no harm. After three crashes of a menu extension the later version writes the DLL's name into
`windows-menu-off.marker` in the configuration folder; 0.5.5 and earlier read any such file as
"Windows' entries are off" and show them again after 「恢复右键菜单里的 Windows 菜单项」 in the
tray menu.

From 0.5.6 the Microsoft Store edition keeps its configuration in
`%APPDATA%\PecoFence` (see "The Microsoft Store edition and the installer share one folder").
A Store edition of 0.5.5 or earlier that is started afterwards finds that folder, shows the same
fences and saves there: Windows hands a packaged program the real folder when its package has
none of the same name (measured with the published 0.5.5 from the Microsoft Store). The folder
`PecoFence.before-shared` in the package folder stays as it is; no version reads it.

## Going back to 0.5.6

A light plugin loaded from a local folder (Settings › 小工具 › 加载本地插件…) comes with 0.5.7;
0.5.6 loads web plugins that way and no light ones. Back in 0.5.6 such a plugin does not run:
its fences stay and say 这个插件还没有安装, and Settings asks for its folder again, which 0.5.6
then refuses. Its registration, its approval, its fences and what it saved stay where they
are for the later version. (Read from the code of 0.5.6; this trip was not run.)

Tool and plugin fences that are tabs of a group come with 0.5.7 (0.5.6 and earlier merge only
fences of icons). 0.5.6 opens such a configuration and keeps the groups: a note, a clock and a
script fence show in their tabs, and back in 0.5.7 the groups are as they were. A light plugin
whose tab is not the one shown when 0.5.6 starts shows its first view there and stands still
(0.5.6 does not tell it that its tab shows). (Run on a test PC with the released 0.5.6: the
steps file tool-tabs.ps1, Run=D. Web plugins as tabs were not tried in 0.5.6.)

The rule condition 「从网上下载的文件」 comes with 0.5.7. 0.5.6 opens a configuration with such a rule
and shows it as a rule for no extension, which takes no file: downloads go by the other rules. Its
first save writes the rule that way, so back in 0.5.7 the condition has to be picked again (or the
copy in the `backups` folder restored, see below). (Run on a test PC with a build that has no such
condition: the steps file web-downloads.ps1, Part=O.)

新栅栏也用这些设置 (Settings › 栅栏) and a 栅栏间距 of 0.5 px come with 0.5.7. 0.5.6 reads the file: every fence
keeps the look it has, new fences are plain ones again (with 默认图标大小 as the button set it), and
the gap is 1 px. The first save of 0.5.6 drops both, so they are to be set again in the later
version. (Run on a test PC with the released 0.5.6: fb286-new-fences.ps1 and
gh269-one-pixel-gap.ps1, Part=O.)

A fence docked at the left or right edge of the screen comes with 0.5.7. In 0.5.6 it is a
rolled-up title row at that edge, which opens downward; once 0.5.6 has saved the
configuration, the fence is no longer docked in 0.5.7 either. (Run on a test PC with the released
0.5.6.)

## Going back to an earlier version from a later one

Versions after 0.3.1 record at every save which version made it (`savedBy` in
`config.json`). When such a version opens a file a later version saved, it first keeps
a copy in the `backups` folder, named for the day and the later version
(`2026-12-01-0.4.0.json`), because its own first save drops what only the later
version knows. When you return to the later version, restore that copy in
Settings → 布局与备份. Like the daily backups, it ages out after seven newer ones.

A plugin that a later version installed and that needs that later version (`minPecoFence` in
its plugin.json) does not start in the version you went back to, from 0.5.6 on: its fence says 需要更新 PecoFence, and its settings and data stay. 0.5.5 and earlier start
such a plugin without the calls it needs. Back in the later version it runs again by itself.

## Windows startup

A normal release launch registers the `PecoFence` startup entry when required.
The legacy `openFence` entry is removed only after a replacement was registered
successfully, or when startup is disabled. When startup is on, the running release
points the entry at its own executable, so the copy that ran last starts with Windows.

Portable and development launches do not change startup entries. Changing the
autostart switch in Settings remains an explicit opt-in/out.

The Microsoft Store edition has no entry of its own: Windows starts it by the package's
startup task, and 「随 Windows 启动」 follows the switch Windows keeps for it. From its 0.5.6
package on, the Store edition also registers a task in Windows' Task Scheduler while that
switch is on, `PecoFence start at sign-in (<user name>)`, which starts it sooner after the
sign-in; switching 「随 Windows 启动」 off deletes the task. The same package has a second
entry in the Start menu, 「PecoFence 设置」 (PecoFence Settings): it opens the settings window
of the running PecoFence, and starts PecoFence when it does not run. After the Store app was
uninstalled, or replaced by a package of 0.5.5 or earlier, the task is still in the Task
Scheduler's library and starts nothing: the program it names went with the package. Windows
deletes it 30 days after PecoFence's last start, and it can be deleted there by hand before.

## Environment overrides

Use the `PECOFENCE_` prefix for application overrides, for example `PECOFENCE_INSTANCE` and
`PECOFENCE_ACRYLIC`. Existing `OPENFENCE_` overrides are still accepted; when both
are defined, the `PECOFENCE_` value wins.
