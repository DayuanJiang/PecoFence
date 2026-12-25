# The icon menu on screen, row by row, against the last release's (2026-12-08: the row of
# Microsoft Defender's menu extension was in 0.5.5's menu and missing from the menu the shell
# helper builds, and no line of the suite saw it: the test-script line item-menu builds a menu
# without a window in front, where that row is missing in every build, and the boxes have no
# such extension).
# Both builds run in this one job, the last release first: the menus of a text file, a
# shortcut, a folder, a picture, two files selected, the fence's own background and the bare
# desktop (Windows' classic menu, Shift + right-click) are opened with the mouse, each twice,
# and the second one is read from the menu on screen (MN_GETHMENU: every row's type, state,
# text, its three bitmap fields, its size, and the pixels of its icon cell), with
# the submenus it opens, two levels deep. shots\menu-rows-old.tsv and menu-rows-new.tsv hold
# the rows, shots\menu-rows-diff.txt what differs; a check per menu says whether the rows are
# the last release's (missing, new, moved, another state, another size, another icon: colour
# values more than two steps apart, since a picture that came through the shell helper is one
# step off in places).
# The kit's test extension stands in for Defender's (needs-window.txt beside it: its row is
# there only when the extension finds the menu's window, at its site or as the thread's
# active window, and its text carries which and that window's scale) and for the ways real
# extensions give a row its picture (pictures.txt: the row's own bitmap at 16 and at 32 px
# whatever the scale, and check mark bitmaps alone). With --var Dark=1 the menus are dark, with --var Scale=150 the desktop is at
# 150 % (the suite line menu-rows-dark-150, of the kind resize): the pictures' colours and
# sizes on screen are compared there too.
#   scripts/wintest/last-release.sh                 the last release, into the @shellext folder
#   run.sh --extra target/wintest-shellext scripts/wintest/tests/menu-rows.ps1
# What is known to differ from the last release is in $Known below, each with its reason.
# Windows changes its own menus in the minutes after a boot (a program it installs, an icon it
# replaces): a target whose menus differ between the two builds is read a second time, the last
# release and this build one right after the other, and only what differs then is a difference
# (shots\menu-rows-old2.tsv and menu-rows-new2.tsv). --var Late=1 makes such a change for the
# line's own proof: a row "PF late row" comes into every file's menu after the last release's
# first reading; the checks pass, and the log names the second look and the row. --var Differ=1
# is the proof the other way: a row "PF new-only row" is in every reading of this build and in
# none of the last release; each target with a file is read a second time, and its check then
# wants that row reported as the one difference.
# A menu taller than the screen scrolls (with the twelve programs on 1600 x 900): a row that is
# not on screen when the menu opens is compared by text, state and size, and its submenu not at
# all (the log names them; Windows gives a row's place as if the menu did not scroll, so the
# rows cannot be read after scrolling either). The last release's own log is kept out of the
# job's guards.
# On a box with the twelve real programs (tests/real-programs.sh <box> install; the suite line
# menu-rows-programs, manual) the same steps compare those programs' rows too.
# The last release builds Windows' part inside pecofence.exe: the test extension is loaded
# there by that build, which is what the shell helper ended. The new build is looked at by a
# check of its own below.
$PfAllowModules = 'the last release builds the icon menu inside pecofence.exe and loads the test extension there'
trap { PfTrap $_; continue }

Add-Type -ReferencedAssemblies System.Drawing @'
using System; using System.Text; using System.Drawing; using System.Runtime.InteropServices; using System.Security.Cryptography;
public static class MrMenu {
  [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
  struct MII { public int cbSize, fMask, fType, fState, wID; public IntPtr hSubMenu, hbmpChecked, hbmpUnchecked, dwItemData; public IntPtr dwTypeData; public int cch; public IntPtr hbmpItem; }
  [StructLayout(LayoutKind.Sequential)] struct BITMAP { public int bmType, bmWidth, bmHeight, bmWidthBytes; public short bmPlanes, bmBitsPixel; public IntPtr bmBits; }
  [StructLayout(LayoutKind.Sequential)] struct RC { public int L, T, R, B; }
  [DllImport("user32.dll")] static extern IntPtr SendMessageW(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] static extern int GetMenuItemCount(IntPtr m);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern bool GetMenuItemInfoW(IntPtr m, uint item, bool byPos, ref MII info);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetMenuStringW(IntPtr m, uint id, StringBuilder s, int n, uint flags);
  [DllImport("user32.dll")] static extern bool GetMenuItemRect(IntPtr h, IntPtr m, uint i, out RC r);
  [DllImport("user32.dll")] static extern int GetMenuDefaultItem(IntPtr m, uint byPos, uint flags);
  [DllImport("gdi32.dll")] static extern int GetObjectW(IntPtr h, int size, out BITMAP b);
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out RC r);
  // A bitmap field of a row: none, one of Windows' own (callback is -1), or its size. A handle
  // of another process cannot be measured from here: "other".
  static string Bmp(IntPtr h) {
    long v = h.ToInt64();
    if (v == 0) return "none";
    if (v >= -1 && v <= 11) return "windows" + v;
    BITMAP b; if (GetObjectW(h, Marshal.SizeOf(typeof(BITMAP)), out b) == 0) return "other";
    return b.bmWidth + "x" + b.bmHeight;
  }
  // The rows of an open popup menu window, one a line:
  // index TAB kind TAB flags TAB icon TAB text TAB L,T,R,B TAB type TAB state TAB bitmaps.
  // kind: sep, row, sub (opens a submenu); flags: grey, checked, radio, default, drawn (drawn by
  // the program that shows the menu: every row of a PecoFence menu is); icon: the pixels of
  // the row's first cell px on screen (the icon cell: 26 px at 100 %), "none" when they are one colour;
  // type and state: MENUITEMINFO's, hexadecimal; bitmaps: the item, checked and unchecked fields.
  [DllImport("user32.dll")] static extern IntPtr MonitorFromPoint(long pt, uint flags);
  [DllImport("shcore.dll")] static extern int GetDpiForMonitor(IntPtr mon, int type, out uint x, out uint y);
  // The scale of the primary monitor, as dots per inch (96 is 100 %).
  public static uint Dpi() { uint x, y; return GetDpiForMonitor(MonitorFromPoint(0, 1), 0, out x, out y) == 0 ? x : 0; }
  public static string Rows(IntPtr menuWnd, int cell) {
    IntPtr m = SendMessageW(menuWnd, 0x01E1, IntPtr.Zero, IntPtr.Zero);
    if (m == IntPtr.Zero) return "";
    var sb = new StringBuilder();
    int n = GetMenuItemCount(m); int def = GetMenuDefaultItem(m, 1, 0);
    // A menu taller than the screen scrolls: a row outside the window, or under one of the two
    // arrow bands (16 px), is not on screen and has no icon cell to read ("unseen").
    RC win; GetWindowRect(menuWnd, out win); bool scrolls = false;
    for (int i = 0; i < n; i++) { RC q; GetMenuItemRect(IntPtr.Zero, m, (uint)i, out q); if (q.T < win.T || q.B > win.B) scrolls = true; }
    int band = scrolls ? 16 : 0;
    for (int i = 0; i < n; i++) {
      var info = new MII(); info.cbSize = Marshal.SizeOf(typeof(MII)); info.fMask = 0x100 | 1 | 2 | 4 | 8 | 0x80;
      GetMenuItemInfoW(m, (uint)i, true, ref info);
      var t = new StringBuilder(512); GetMenuStringW(m, (uint)i, t, 512, 0x400);
      RC r; GetMenuItemRect(IntPtr.Zero, m, (uint)i, out r);
      bool sep = (info.fType & 0x800) != 0;
      string kind = sep ? "sep" : info.hSubMenu != IntPtr.Zero ? "sub" : "row";
      string flags = ((info.fState & 3) != 0 ? "grey " : "") + ((info.fState & 8) != 0 ? "checked " : "") + ((info.fType & 0x200) != 0 ? "radio " : "") + (i == def ? "default " : "") + ((info.fType & 0x100) != 0 ? "drawn " : "");
      bool seen = r.T >= win.T + band && r.B <= win.B - band;
      string icon = sep ? "" : !seen ? "unseen" : Cell(r.L, r.T, Math.Min(cell, r.R - r.L), r.B - r.T);
      sb.Append(i + "\t" + kind + "\t" + flags.Trim() + "\t" + icon + "\t" + t.ToString().Replace("\t", " ~ ").Replace("&", "") + "\t" + r.L + "," + r.T + "," + r.R + "," + r.B
        + "\t" + info.fType.ToString("x") + "\t" + info.fState.ToString("x") + "\t" + Bmp(info.hbmpItem) + "/" + Bmp(info.hbmpChecked) + "/" + Bmp(info.hbmpUnchecked) + "\n");
    }
    return sb.ToString();
  }
  static string Cell(int x, int y, int w, int h) {
    if (w <= 0 || h <= 0) return "none";
    using (var b = new Bitmap(w, h)) {
      using (var g = Graphics.FromImage(b)) g.CopyFromScreen(x, y, 0, 0, new Size(w, h));
      var bytes = new byte[w * h * 3]; int k = 0; bool flat = true; Color first = b.GetPixel(0, 0);
      for (int yy = 0; yy < h; yy++) for (int xx = 0; xx < w; xx++) {
        Color c = b.GetPixel(xx, yy); bytes[k++] = c.R; bytes[k++] = c.G; bytes[k++] = c.B;
        if (c != first) flat = false;
      }
      return flat ? "none" : Convert.ToBase64String(bytes);
    }
  }
  // A short name for an icon cell's pixels, for the table.
  public static string Hash(string cell) {
    if (cell == "none" || cell == "" || cell == "unseen") return cell;
    using (var md5 = MD5.Create()) return BitConverter.ToString(md5.ComputeHash(Convert.FromBase64String(cell)), 0, 4).Replace("-", "").ToLowerInvariant();
  }
  // How many colour values of two icon cells are more than two steps apart (of 255): -1 when
  // one has an icon and the other none, or their sizes differ; 0 when a row was not on screen
  // in one of the two menus. A picture that went through
  // the shell helper is one step off in places (its transparency is worked in twice).
  public static int Far(string a, string b) {
    if (a == b || a == "unseen" || b == "unseen") return 0;
    if (a == "none" || b == "none" || a == "" || b == "") return -1;
    byte[] x = Convert.FromBase64String(a), y = Convert.FromBase64String(b);
    if (x.Length != y.Length) return -1;
    int far = 0; for (int i = 0; i < x.Length; i++) if (Math.Abs(x[i] - y[i]) > 2) far++;
    return far;
  }
}
'@

# What is known to differ from the last release, each with its reason: a regular expression
# over a line of the difference list ("<menu> | <submenu path> | <what>: <row>").
$Known = @(
  @('\| missing in this build: sub\|\|Bandizip$|^[^|]+\| Bandizip \| missing in this build: ', 'Bandizip''s packaged entry, which File Explorer''s classic menu leaves out: its command refuses the question Windows asks under the flag Explorer builds that menu with (CMF_ASYNCVERBSTATE), which the menu of an icon is built with since 0.5.6; Bandizip''s own entries stay (CHANGELOG, feedback #275)'),
  @('\| only in this build: sub\|\|Cast to Device$|^[^|]+\| Cast to Device \| only in this build: ', 'Windows'' own row for pictures, music and videos, which File Explorer''s classic menu has: it comes with the flag Explorer builds that menu with (CMF_ASYNCVERBSTATE), which the menu of an icon is built with since 0.5.6; the release before built it without'),
  @('^fence background \| top \| only in this build: row\|[^|]*\|(Filter…|筛选…) ~ Ctrl\+F$', '筛选… in the menu of an ordinary fence: Ctrl+F and this row filter every fence that shows icons in a frame since PR #333 (GitHub #332); the last release had them in folder fences and smart fences only.'),
  @('^fence background \| New \| only in this build: row\|[^|]*\|(Rich Text Document|RTF 文档|RTF 格式)$', 'RTF 文档 in the fence menu''s 新建 where Windows offers it (Windows 10: File Explorer''s own 新建 has it): its starting content is text in the registry, and the last release read starting bytes alone and left the kind out.')
  @('^[^|]+\| top \| only in this build: row\|[^|]*\|(Rename|重命名)( ~ F2)?$', '重命名 in the menu of several icons, as in File Explorer (feedback #392): one name for all of them; until the next release is the one compared with')
)
# On a box with WinRAR (the twelve real programs): the last release's helper told the
# extensions Windows 6.2, and WinRAR put its entries straight into the menu; this build's has
# them in the submenu 「WinRAR」 File Explorer's menu has (feedback #372). The menu's widest row
# went with them, so every row of the top menu is narrower. Until the next release is the
# baseline.
if (Test-Path 'C:\Program Files\WinRAR\RarExt.dll') {
  $rar = 'WinRAR''s entries in one submenu, as in File Explorer''s menu: the shell helper names Windows 10 and 11 in its manifest, and WinRAR is told the Windows the PC runs (the last release: 6.2, for which WinRAR puts them straight into the menu; feedback #372)'
  $Known += , @('\| top \| only in this build: sub\|\|WinRAR$', $rar)
  $Known += , @('\| top \| missing in this build: row\|\|(添加到压缩文件|添加到 ".*\.rar"|压缩并通过邮件发送|压缩到 ".*\.rar" 并通过邮件发送|用 WinRAR 打开|解压文件|解压到)', $rar)
  $Known += , @('\| WinRAR \| only in this build: row\|\|', $rar)
  $Known += , @('\| top \| another size \(\d+x(\d+) -> \d+x\1\): ', 'the top menu is narrower without WinRAR''s four entries, the widest of which was its widest row (feedback #372)')
}
if (-not $Old) { $Old = "$PfExtra\last-release" }
# --var Dark=1: PecoFence's dark theme in both builds (its menus are dark, and what Windows and
# the extensions give a dark program shows: the picture of 「共享」 is white there).
# --var Scale=150: the desktop at that scale, asked of tests/free-placement.sh (the suite's
# "resize" lines), on a screen of the same size in DIPs: a picture that is not made for the
# scale shows whether it is drawn at its own size.
if (-not $Scale) { $Scale = 100 }
$MrS = [int]$Scale / 100
$MrDark = "$Dark" -eq '1'
# --var Style=windows11: 菜单样式 Windows 11, where PecoFence draws the rows itself (the default
# is 紧凑: Windows draws them). A row's picture goes another way in each.
$ExtDir = "$PfRun\ext"
$ExtClsid = '{7C0F1E5A-51B6-4E0C-9C55-70F5C0F3A167}'
$ExtKeys = @('HKCU:\Software\Classes\*\shellex\ContextMenuHandlers\PfFaultTest', 'HKCU:\Software\Classes\Directory\shellex\ContextMenuHandlers\PfFaultTest')
$script:MrData = @{ old = @(); new = @() }
function MrRows($h) {
  $rows = @()
  foreach ($line in ([MrMenu]::Rows($h, [int][math]::Round(26 * $MrS)) -split "`n")) {
    if (-not $line) { continue }
    $p = $line -split "`t"; $r = $p[5] -split ','
    $rows += [pscustomobject]@{ i = [int]$p[0]; kind = $p[1]; flags = $p[2]; icon = $p[3]; text = $p[4]; x = [int](([int]$r[0] + [int]$r[2]) / 2); y = [int](([int]$r[1] + [int]$r[3]) / 2); size = "$([int]$r[2] - [int]$r[0])x$([int]$r[3] - [int]$r[1])"; type = $p[6]; state = $p[7]; bitmaps = $p[8] }
  }
  return $rows
}
function MrSafe($s) { return (($s -replace '[^\w.-]+', '_') -replace '^_|_$', '') }
# Writes down an open menu and, row by row, the submenus it opens (two levels below the menu).
function MrDump($build, $target, $path, $h, $open) {
  Start-Sleep -Milliseconds 900
  $rows = @(MrRows $h)
  $unseen = @($rows | Where-Object { $_.icon -eq 'unseen' }).Count
  if ($unseen) { Log "menu '$target' '$path' is taller than the screen: $($rows.Count) rows, $unseen of them not on screen" }
  $r = Rect $h
  Crop ("mr-$build-$(MrSafe $target)-$(if ($path) { MrSafe $path } else { 'top' })") ([math]::Max(0, $r.L - 4)) ([math]::Max(0, $r.T - 4)) ($r.R - $r.L + 8) ($r.B - $r.T + 8) | Out-Null
  foreach ($row in $rows) {
    $script:MrData[$build] += [pscustomobject]@{ target = $target; path = $path; kind = $row.kind; flags = $row.flags; icon = $row.icon; text = $row.text; size = $row.size }
    "$target`t$path`t$($row.i)`t$($row.kind)`t$($row.flags)`t$([MrMenu]::Hash($row.icon))`t$($row.text)`t$($row.size)`t$($row.type)`t$($row.state)`t$($row.bitmaps)" | Add-Content "$PfShots\menu-rows-$build.tsv" -Encoding UTF8
  }
  if (@($open).Count -ge 3) { return }
  foreach ($row in @($rows | Where-Object { $_.kind -eq 'sub' -and $_.flags -notmatch 'grey' })) {
    $name = if ($row.text) { $row.text } else { "row $($row.i)" }
    $below = ("$path > $name").TrimStart(' >')
    if ($row.icon -eq 'unseen') { $script:MrData[$build] += [pscustomobject]@{ target = $target; path = $below; kind = 'not on screen'; flags = ''; icon = ''; text = ''; size = '' }; continue }
    [G]::Click($row.x, $row.y)
    $sub = $null
    for ($i = 0; $i -lt 40 -and -not $sub; $i++) { Start-Sleep -Milliseconds 100; $sub = @([W]::Tops('#32768') | Where-Object { $open -notcontains $_ }) | Select-Object -First 1 }
    if (-not $sub) { $script:MrData[$build] += [pscustomobject]@{ target = $target; path = $below; kind = 'not opened'; flags = ''; icon = ''; text = ''; size = '' }; continue }
    MrDump $build $target $below $sub (@($open) + @($sub))
    # Left closes the submenu that is open and leaves its parent.
    [G]::Press(0x25); Start-Sleep -Milliseconds 300
  }
}
function MrPt($start) {
  $it = @(@(PfJson item list --fence MR) | Where-Object { $_ -and "$($_.name)" -like "$start*" }) | Select-Object -First 1
  if (-not $it) { Log "MrPt: nothing in MR starts with '$start'"; return $null }
  # ItemPt reckons the title and the rows in px at 100 %: below the fence's top they grow with the scale.
  $p = ItemPt 'MR' $it.name
  if ($p -and $MrS -ne 1) { $top = (FenceGet 'MR').windowRect.y; $p = @($p[0], [int]($top + ($p[1] - $top) * $MrS)) }
  return $p
}
# Opens the menu of a target with the mouse; the menu's window, or zero.
function MrOpen($t) {
  CloseMenus
  if ($t.icon) {
    $p = MrPt $t.icon
    if (-not $p) { return [IntPtr]::Zero }
    [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 300
    if ($t.second) { $q = MrPt $t.second; [G]::KeyDown(0x11); [G]::Click($q[0], $q[1]); [G]::KeyUp(0x11); Start-Sleep -Milliseconds 300; $p = $q }
    [G]::RClick($p[0], $p[1])
  } elseif ($t.name -eq 'fence background') {
    $f = FenceGet 'MR'
    [G]::RClick([int]($f.windowRect.x + $f.windowRect.w - 60), [int]($f.windowRect.y + $f.windowRect.h - 40))
  } else {
    # The bare desktop, with Shift: Windows' classic menu (the Windows 11 one is no popup menu).
    [G]::KeyDown(0x10); [G]::RClick([int](1450 * $MrS), [int](700 * $MrS)); Start-Sleep -Milliseconds 100; [G]::KeyUp(0x10)
  }
  return (MenuWin 15)
}
# The desktop comes first: Explorer makes its list of the kinds its 新建 offers when that submenu
# is first opened, and the fence menu's 新建 reads the list. With the desktop last the first
# build met a PC without the list and the second one with it (the Windows 10 guest: two rows
# more in the fence menu's 新建 of the second build, "listed=0" against "listed=9").
$Targets = @(
  @{ name = 'desktop' },
  @{ name = 'text file'; icon = 'mr text' }, @{ name = 'shortcut'; icon = 'mr link' }, @{ name = 'folder'; icon = 'mr folder' },
  @{ name = 'picture'; icon = 'mr picture' }, @{ name = 'two files'; icon = 'mr two a'; second = 'mr two b' },
  @{ name = 'fence background' }
)
# One build: started, the fence made, every target's menu (or the ones named) opened twice and the second read.
function MrBuild($build, $from, $only = @()) {
  if (Get-Process pecofence -ErrorAction SilentlyContinue) { PfQuit }
  Get-ChildItem -LiteralPath $PfApp -Force -ErrorAction SilentlyContinue | Remove-Item -Recurse -Force -ErrorAction SilentlyContinue
  Copy-Item "$from\*" $PfApp -Recurse -Force
  $version = (Get-Item "$PfApp\pecofence.exe").VersionInfo.FileVersion
  Log "build '$build': $from, version $version, shell helper beside it: $(Test-Path "$PfApp\pecofence-shell.exe")"
  Remove-Item "$PfShots\menu-rows-$build.tsv" -ErrorAction SilentlyContinue
  # Differ=1: a row that every reading of this build has and no reading of the last release.
  if ($Differ) {
    if ($build -like 'new*') {
      & reg.exe add 'HKCU\Software\Classes\*\shell\pfonlynew' /ve /d 'PF new-only row' /f | Out-Null
      & reg.exe add 'HKCU\Software\Classes\*\shell\pfonlynew\command' /ve /d 'cmd.exe /c rem' /f | Out-Null
    } else { & reg.exe delete 'HKCU\Software\Classes\*\shell\pfonlynew' /f 2>$null | Out-Null }
  }
  PfStart
  Pf settings set featureTips false | Out-Null
  if ($MrDark) { Pf settings set theme dark | Out-Null; Start-Sleep -Seconds 1 }
  if ($Style) { Pf settings set menuStyle $Style | Out-Null; Start-Sleep -Milliseconds 500 }
  Log "build '$build': theme $(Pf settings get theme), menuStyle $(Pf settings get menuStyle), scale $Scale %"
  ClearFences | Out-Null
  Pf fence create --title MR --rect "$([int](300 * $MrS)),$([int](120 * $MrS)),$([int](700 * $MrS)),$([int](260 * $MrS))" | Out-Null
  Start-Sleep -Seconds 2
  Pf item move $script:MrFiles --to MR | Out-Null
  Pf fence set MR sort name | Out-Null
  $null = PfWaitLog 'shell menu prewarmed|shell menu prewarm failed|shell menu not prewarmed' 60
  Start-Sleep -Seconds 2
  foreach ($t in $Targets) {
    if ($only.Count -and $only -notcontains $t.name) { continue }
    $first = MrOpen $t
    Start-Sleep -Milliseconds 1200
    $m = MrOpen $t
    if ($m -eq [IntPtr]::Zero) {
      Log "build '$build' target '$($t.name)': no menu (the first try: $first)"
      $script:MrData[$build] += [pscustomobject]@{ target = $t.name; path = ''; kind = 'no menu'; flags = ''; icon = ''; text = ''; size = '' }
      continue
    }
    MrDump $build $t.name '' $m @($m)
    CloseMenus; Start-Sleep -Milliseconds 400
  }
  CloseMenus
  $mine = @($script:MrData[$build])
  Log "build '$build': $(@($mine | Group-Object { "$($_.target)|$($_.path)" }).Count) menus, $($mine.Count) rows"
}
# A row as it is compared. The test extension's row names where its window came from, which
# is the thread's active window in the last release and the menu's site in the shell helper.
function MrKey($r) { return "$($r.kind)|$($r.flags)|$($r.text -replace '\((site|active) (\d+)\)', '(window $2)')" }
# With --var Style=windows11 the menu of an icon has the rows of the last release's compact menu in
# another arrangement (0.5.7: five of them are buttons, 属性 is the last one), drawn by PecoFence:
# there the rows are compared as a set, by kind, state and name.
function MrLoose($t) { return ($Style -eq 'windows11' -and $t.icon) }
function MrName($r) {
  $flags = (@("$($r.flags)" -split ' ' | Where-Object { @('grey', 'checked', 'radio') -contains $_ }) -join ' ')
  return "$($r.kind)|$flags|$((($r.text -split ' ~ ')[0] -replace '\(\w\)', '' -replace '\((site|active) (\d+)\)', '(window $2)').Trim())"
}

# What differs between two readings of one target's menus (the keys of $script:MrData), one line each.
function MrDiff($t, $ok, $nk) {
  $o = @($script:MrData[$ok] | Where-Object { $_.target -eq $t.name }); $n = @($script:MrData[$nk] | Where-Object { $_.target -eq $t.name })
  $mine = @()
  foreach ($path in @(@($o) + @($n) | ForEach-Object { $_.path } | Select-Object -Unique)) {
    $a = @($o | Where-Object { $_.path -eq $path }); $b = @($n | Where-Object { $_.path -eq $path })
    if (@(@($a) + @($b) | Where-Object { $_.kind -eq 'not on screen' }).Count) { $script:MrSkipped += "$($t.name) | $path"; continue }
    $ka = @($a | ForEach-Object { MrKey $_ }); $kb = @($b | ForEach-Object { MrKey $_ })
    $where = "$($t.name) | $(if ($path) { $path } else { 'top' })"
    if (MrLoose $t) {
      $ka = @($a | Where-Object { $_.kind -ne 'sep' } | ForEach-Object { MrName $_ }); $kb = @($b | Where-Object { $_.kind -ne 'sep' } | ForEach-Object { MrName $_ })
      foreach ($d in @(Compare-Object $ka $kb -SyncWindow 200)) { $mine += "$where | $(if ($d.SideIndicator -eq '<=') { 'missing in this build' } else { 'only in this build' }): $($d.InputObject)" }
      # The buttons' icons are not where a row has its icon: icon-menu-w11.ps1 has pictures of them.
      foreach ($r in @($a | Where-Object { $_.icon -and $_.icon -ne 'none' -and $_.icon -ne 'unseen' -and $_.text -notmatch '^(Cut|Copy|Rename|Share|Delete)( ~|$)' })) {
        $now = @($b | Where-Object { (MrName $_) -eq (MrName $r) }) | Select-Object -First 1
        if ($now -and $now.icon -eq 'none') { $mine += "$where | no picture any more: $(MrName $r)" }
      }
      continue
    }
    foreach ($d in @(Compare-Object $ka $kb -SyncWindow 200)) { $mine += "$where | $(if ($d.SideIndicator -eq '<=') { 'missing in this build' } else { 'only in this build' }): $($d.InputObject)" }
    if (($ka -join "`n") -ne ($kb -join "`n") -and -not @(Compare-Object $ka $kb -SyncWindow 200).Count) { $mine += "$where | the same rows in another order: $($kb -join ' / ')" }
    # The rows both have, in order: their size and their icon.
    $used = @{}
    for ($i = 0; $i -lt $a.Count; $i++) {
      $j = -1
      for ($k = 0; $k -lt $b.Count; $k++) { if (-not $used[$k] -and $kb[$k] -eq $ka[$i]) { $j = $k; break } }
      if ($j -lt 0) { continue }
      $used[$j] = $true
      if ($a[$i].size -ne $b[$j].size) { $mine += "$where | another size ($($a[$i].size) -> $($b[$j].size)): $($ka[$i])" }
      $far = [MrMenu]::Far($a[$i].icon, $b[$j].icon)
      if ($far -ne 0) { $mine += "$where | another icon ($([MrMenu]::Hash($a[$i].icon)) -> $([MrMenu]::Hash($b[$j].icon)), $(if ($far -lt 0) { 'one has none' } else { "$far colour values more than two steps apart" })): $($ka[$i])" }
    }
  }
  return @{ mine = @($mine); o = $o; n = $n }
}
function MrReal($mine) { return @($mine | Where-Object { $line = $_; -not @($Known | Where-Object { $line -match $_[0] }).Count }) }

# File Explorer's own classic menu of the text file, read in a window on the desktop's folder
# (Shift + right-click): what Windows itself offers at that moment, read before the builds and
# after them for the log (in the Windows 10 guest, which is online, Windows put "Ask Copilot"
# into every file's menu 153 to 173 s after the boot, in the middle of the job). '' when it
# cannot be read.
function MrWindowsOwn() {
  trap { Log "Windows' own menu was not read: $_"; CloseMenus; CloseWindows; return '' }
  Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
  CloseWindows
  Start-Process explorer.exe $PfDesk
  $win = $null
  for ($i = 0; $i -lt 50 -and -not $win; $i++) { Start-Sleep -Milliseconds 200; $win = @((New-Object -ComObject Shell.Application).Windows()) | Where-Object { try { $_.Document.Folder.Self.Path -eq $PfDesk } catch { $false } } | Select-Object -First 1 }
  if (-not $win) { return '' }
  $win.Left = 60; $win.Top = 60; $win.Width = [int]([G]::GetSystemMetrics(0) * 0.6); $win.Height = [int]([G]::GetSystemMetrics(1) * 0.7); Start-Sleep -Seconds 2
  $item = UiaFind ([IntPtr]$win.HWND) 'mr text.txt'; if (-not $item) { $item = UiaFind ([IntPtr]$win.HWND) 'mr text' }
  if (-not $item) { CloseWindows; return '' }
  $r = $item.Current.BoundingRectangle
  $x = [int]($r.X + 20); $y = [int]($r.Y + $r.Height / 2)
  [G]::Click($x, $y); Start-Sleep -Milliseconds 400
  [G]::KeyDown(0x10); [G]::RClick($x, $y); Start-Sleep -Milliseconds 150; [G]::KeyUp(0x10)
  $m = MenuWin 8; Start-Sleep -Milliseconds 900
  $rows = if ($m -ne [IntPtr]::Zero) { "$(MenuTexts $m)" } else { '' }
  CloseMenus; CloseWindows
  return $rows
}

Case 'setup'
CloseWindows
$has = Test-Path "$Old\pecofence.exe"
Check 'the last release is there to compare with (scripts/wintest/last-release.sh, then --extra @shellext)' $has "$Old"
$dll = Test-Path "$PfExtra\pf_shellext_fault.dll"
Check 'the test extension is there (--extra target/wintest-shellext)' $dll
if ($has -and $dll) {
  $text = DeskFile 'mr text.txt'; $ta = DeskFile 'mr two a.txt'; $tb = DeskFile 'mr two b.txt'
  $folder = Join-Path $PfDesk 'mr folder'; New-Item -ItemType Directory -Force $folder | Out-Null; Set-Content "$folder\inside.txt" 'x'
  $link = DeskLink 'mr link.lnk'
  $picture = Join-Path $PfDesk 'mr picture.png'
  $bmp = New-Object Drawing.Bitmap 64, 64; $gfx = [Drawing.Graphics]::FromImage($bmp); $gfx.Clear([Drawing.Color]::SteelBlue); $gfx.Dispose(); $bmp.Save($picture, [Drawing.Imaging.ImageFormat]::Png); $bmp.Dispose()
  $script:MrFiles = @($text, $ta, $tb, $folder, $link, $picture)
  # Before the test extension is registered: File Explorer would load it and keep its file open.
  $script:MrOwn0 = MrWindowsOwn
  Log "Windows' own menu of the text file before the builds: $($script:MrOwn0)"
  # The test extension for files and folders: its row needs the menu's window.
  New-Item -ItemType Directory -Force $ExtDir | Out-Null
  Copy-Item "$PfExtra\pf_shellext_fault.dll" $ExtDir -Force
  Set-Content "$ExtDir\needs-window.txt" '1' -Encoding ASCII
  Set-Content "$ExtDir\pictures.txt" '1' -Encoding ASCII
  New-Item -Path "HKCU:\Software\Classes\CLSID\$ExtClsid\InprocServer32" -Force | Out-Null
  Set-ItemProperty -Path "HKCU:\Software\Classes\CLSID\$ExtClsid\InprocServer32" -Name '(default)' -Value "$ExtDir\pf_shellext_fault.dll"
  Set-ItemProperty -Path "HKCU:\Software\Classes\CLSID\$ExtClsid\InprocServer32" -Name 'ThreadingModel' -Value 'Apartment'
  foreach ($k in $ExtKeys) { New-Item -Path $k -Force | Out-Null; Set-ItemProperty -LiteralPath $k -Name '(default)' -Value $ExtClsid }

  if ($MrS -ne 1) {
    Case "the desktop at $Scale %"
    Set-Content C:\pf\resize-want.txt "$([int](1600 * $MrS))x$([int](900 * $MrS))@$Scale" -Encoding ASCII
    for ($k = 0; $k -lt 150 -and (Test-Path C:\pf\resize-want.txt); $k++) { Start-Sleep -Seconds 1 }
    Start-Sleep -Seconds 10
    Check "the desktop is at $Scale % (tests/free-placement.sh answers the request: a suite line of the kind resize)" ([MrMenu]::Dpi() -eq [int](96 * $MrS)) "dpi $([MrMenu]::Dpi()), screen $([G]::GetSystemMetrics(0))x$([G]::GetSystemMetrics(1))"
  }
  Case 'the last release'
  MrBuild 'old' $Old
  PfQuit
  # The guards at the end of the job judge this build: the last release's logs go beside the
  # tables (its icon menu is built on its UI thread, which the stall guard would count). Its
  # shareable log too: left where it was, it became this build's earlier log, and its line
  # "slow command ... ItemMenu" (326 and 309 ms in two runs) was read as this build's.
  Move-Item -LiteralPath (PfLogPath) "$PfShots\app-last-release.log" -Force -ErrorAction SilentlyContinue
  Move-Item -LiteralPath (ShareLog) "$PfShots\app-last-release.share.log" -Force -ErrorAction SilentlyContinue
  if ($Late) {
    & reg.exe add 'HKCU\Software\Classes\*\shell\pflate' /ve /d 'PF late row' /f | Out-Null
    & reg.exe add 'HKCU\Software\Classes\*\shell\pflate\command' /ve /d 'cmd.exe /c rem' /f | Out-Null
    Log 'Late=1: a row "PF late row" is in every file''s menu from here on, as a program that Windows installs meanwhile puts one there'
  }
  Case 'this build'
  MrBuild 'new' $PfBin
  # The module guard's rule, for this build's process alone: nothing from outside its own
  # folder and Windows' in it, but what the guard's list lets in.
  $exeDir = (Resolve-Path $PfApp).Path
  $foreign = @(Get-Process pecofence -ErrorAction SilentlyContinue | ForEach-Object { $_.Modules } | ForEach-Object { $_.FileName } | Where-Object {
    $m = $_; $m -and $m -notlike "$exeDir\*" -and $m -notlike "$env:SystemRoot\*" -and -not @($ModLetIn | Where-Object { $m -match $_[0] }).Count -and $script:ModIme -notcontains ([IO.Path]::GetDirectoryName($m)).ToLowerInvariant() })
  Check 'no other program''s module is in pecofence.exe of this build after its menus' ($foreign.Count -eq 0) ($foreign -join '; ')

  Case 'the menus on screen are the last release''s'
  $script:MrSkipped = @()
  # Windows changes its own menus by itself in the minutes after a boot: on the guests "Ask Copilot"
  # came into every file's menu 153 to 173 s after the boot, and the icon of "Snip & Sketch" in
  # 打开方式 changed some minutes later. A build read before such a change and a build read after it
  # differ by Windows' doing. So a target whose menus differ is read once more, the last release
  # and this build one right after the other, and only what differs then is a difference.
  $again = @($Targets | Where-Object { @(MrReal (MrDiff $_ 'old' 'new').mine).Count -gt 0 })
  $firstLook = @{}
  if ($again.Count) {
    foreach ($t in $again) { $firstLook[$t.name] = @(MrReal (MrDiff $t 'old' 'new').mine) }
    Log "a second look: the menus of $(@($again | ForEach-Object { $_.name }) -join ', ') differ between the two builds; both are read once more, one right after the other"
    $script:MrSkipped = @()
    $script:MrData['old2'] = @(); $script:MrData['new2'] = @()
    MrBuild 'old2' $Old @($again | ForEach-Object { $_.name })
    PfQuit
    Move-Item -LiteralPath (PfLogPath) "$PfShots\app-last-release-2.log" -Force -ErrorAction SilentlyContinue
    Move-Item -LiteralPath (ShareLog) "$PfShots\app-last-release-2.share.log" -Force -ErrorAction SilentlyContinue
    MrBuild 'new2' $PfBin @($again | ForEach-Object { $_.name })
  }
  # The menus of both builds are read: the test extension goes before File Explorer is asked again.
  foreach ($k in $ExtKeys) { Remove-Item -LiteralPath $k -Force -ErrorAction SilentlyContinue }
  Remove-Item -Path "HKCU:\Software\Classes\CLSID\$ExtClsid" -Recurse -Force -ErrorAction SilentlyContinue
  $script:MrOwn1 = MrWindowsOwn
  $own0 = @($script:MrOwn0 -split ' \| '); $own1 = @($script:MrOwn1 -split ' \| ')
  $came = @($own1 | Where-Object { $own0 -notcontains $_ }); $went = @($own0 | Where-Object { $own1 -notcontains $_ })
  Log "Windows' own menu of a file, before the builds and after them: $(if ($script:MrOwn0 -eq $script:MrOwn1) { 'the same' } else { "changed by Windows meanwhile (came: $($came -join ', '); went: $($went -join ', '))" }); read before: $([bool]$script:MrOwn0), after: $([bool]$script:MrOwn1)"
  $diff = @()
  foreach ($t in $Targets) {
    $second = $firstLook.ContainsKey($t.name)
    $d = if ($second) { MrDiff $t 'old2' 'new2' } else { MrDiff $t 'old' 'new' }
    $mine = @($d.mine); $o = @($d.o); $n = @($d.n)
    $real = @(MrReal $mine)
    $told = @($mine | Where-Object { $real -notcontains $_ })
    $diff += $mine
    $rows = "$($o.Count) rows in the last release, $($n.Count) in this build"
    if ($second) { $rows += "; read a second time, the first reading differed by: $(@($firstLook[$t.name] | Select-Object -First 3) -join ' || ')" }
    $shown = $o.Count -gt 1 -and $n.Count -gt 1 -and -not @(@($o) + @($n) | Where-Object { $_.kind -eq 'no menu' }).Count
    if ($Differ -and $second) {
      # The line's own proof: the row only this build has is still a difference after the second reading.
      $kept = @($real | Where-Object { $_ -match 'only in this build: row\|[^|]*\|PF new-only row$' })
      Check "$($t.name): a row that only this build has is still reported after the second reading (Differ=1)" ($kept.Count -eq 1 -and $real.Count -eq 1) "$rows; reported: $(@($real | Select-Object -First 4) -join ' || ')"
      continue
    }
    Check "$($t.name): the menu on screen has the last release's rows" ($shown -and $real.Count -eq 0) "$rows; known differences $($told.Count); $(@($real | Select-Object -First 4) -join ' || ')"
  }
  if ($script:MrSkipped.Count) { Log "submenus not compared, their row is not on screen in a menu taller than the screen: $($script:MrSkipped -join ' ;; ')" }
  if ($diff.Count) { $diff | Set-Content "$PfShots\menu-rows-diff.txt" -Encoding UTF8 } else { 'no difference' | Set-Content "$PfShots\menu-rows-diff.txt" -Encoding UTF8 }
  $win = @($script:MrData.new | Where-Object { $_.text -match '^PF window test \(site \d+\)$' -and -not $_.path })
  $winOld = @($script:MrData.old | Where-Object { $_.text -match '^PF window test \(active \d+\)$' -and -not $_.path })
  Check 'the extension that needs the menu''s window has its row in this build, by the menu''s site' ($win.Count -ge 5) "this build: $(@($win | ForEach-Object { "$($_.target): $($_.text)" }) -join ', '); the last release: $(@($winOld | ForEach-Object { "$($_.target): $($_.text)" }) -join ', ')"

  $pics = @($script:MrData.new | Where-Object { $_.text -match '^PF picture ' -and $_.target -eq 'text file' -and -not $_.path })
  Check 'the test extension''s three entries with pictures are in this build''s menu, each with a picture' ($pics.Count -eq 3 -and -not @($pics | Where-Object { $_.icon -eq 'none' }).Count) (@($pics | ForEach-Object { "$($_.text): $(if ($_.icon -eq 'none') { 'no picture' } else { [MrMenu]::Hash($_.icon) })" }) -join ', ')

  Case 'cleanup'
  PfQuit
  if ($Late) { & reg.exe delete 'HKCU\Software\Classes\*\shell\pflate' /f | Out-Null }
  if ($Differ) { & reg.exe delete 'HKCU\Software\Classes\*\shell\pfonlynew' /f 2>$null | Out-Null }
  if ($MrS -ne 1) {
    Set-Content C:\pf\resize-want.txt '1600x900' -Encoding ASCII
    for ($k = 0; $k -lt 150 -and (Test-Path C:\pf\resize-want.txt); $k++) { Start-Sleep -Seconds 1 }
    Start-Sleep -Seconds 8
  }
  foreach ($k in $ExtKeys) { Remove-Item -LiteralPath $k -Force -ErrorAction SilentlyContinue }
  Remove-Item -Path "HKCU:\Software\Classes\CLSID\$ExtClsid" -Recurse -Force -ErrorAction SilentlyContinue
  foreach ($f in $script:MrFiles) { Remove-Item -LiteralPath $f -Recurse -Force -ErrorAction SilentlyContinue }
  # The released 0.5.6 ran on this box.
  ShellAgain
  Check 'the test extension is no longer registered' (-not (Test-Path -LiteralPath $ExtKeys[0]) -and -not (Test-Path -LiteralPath $ExtKeys[1]))
}
