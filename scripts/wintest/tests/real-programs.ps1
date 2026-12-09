# Real programs' extensions in the icon menu (the lead's word of 2026-12-06: part of every
# release test). On a box with twelve real programs installed (7-Zip, WinRAR, Bandizip,
# TortoiseSVN, TortoiseGit, Git for Windows, Notepad++, Visual Studio Code, PowerToys, Baidu
# Netdisk, Dropbox, Nutstore: assets/real-programs/installers.txt has versions and addresses):
#   M  the menu of nine kinds of icon (a file, a folder, a shortcut, a zip, two files, a
#      Subversion working copy, a Git repository, a file under Subversion and one under Git in
#      folder fences), each opened twice and the second written down row by row with every
#      submenu, three levels deep: shots\rp-menus.tsv (kind of icon, the submenu's path, the
#      row's place, separator / row / submenu, state, a hash of the pixels of the row's icon
#      cell, text, the row's size) and a picture of every menu
#   E  one entry of each program chosen: it runs once (one new archive on the desktop, or one
#      new process or window of the program); shots\rp-entries.tsv
#   P  属性 of each kind of icon by Alt+Enter: the sheet's pages (the Subversion and the Git
#      page among them); shots\rp-pages.tsv
# The job's own checks say that menus, entries and pages are there and, with the module guard,
# that none of the twelve programs' modules is in pecofence.exe. Whether a build's menus are
# the last release's is told by the comparison of two runs:
#   tests/real-programs.sh <box> install                       (a box of your own; 6 minutes)
#   run.sh --box <box> --bin <the last release> --out <old> tests/real-programs.ps1
#   run.sh --box <box> --out <new> tests/real-programs.ps1
#   python3 -I scripts/wintest/real-programs-compare.py <old>/real-programs <new>/real-programs
#   tests/real-programs.sh <box> remove                        (then drop the box)
# Compare on a screen taller than the tallest menu (WINTEST_SIZE=2560x1440 box.sh up <box>, after
# the box's RDP link was ended): with the twelve programs the menus are 921 to 1151 px high and
# scroll on 1600x900, the icon cells of the two or three rows at the fold are read wrong, and when
# one build's menu has a row more they come out one row apart (0.5.6 against 0.5.5, which had
# Bandizip's packaged entry: 21 icon cells differed on 1600x900, none on 2560x1440).
# The comparison lists every row that is missing, new, moved, in another state, of another
# size or with another icon, program by program, and ends with 1 when there is one. On
# 2026-12-06 (0.5.6's candidate against the build before the shell helper): 95 menus, 1,055
# rows, no difference. A release from before the helper fails the module guard here (21
# modules, loaded by the menu it builds unseen after its start): that is what the helper ended.
# The first run on a box fresh from its installs is not for comparing: Windows makes some of
# its own icons (Open with's programs, Give access to, the Git and Terminal rows) one step of
# a colour value different that once (33 icon cells here, with either build). Run one build
# once before the two runs that are compared.
# Manual, because the box needs an administrator first (the installs). English interface,
# 1600x900 at 100 %. What the steps cannot do: with twelve programs the menus of the zip and
# of the file under Subversion are taller than the screen and scroll, so rows below the fold
# are compared by text and state, and a submenu down there is not opened; Dropbox and Nutstore
# are not signed in, so Dropbox adds no row and Nutstore's entry shows nothing.
# The first menus take 0.3 to 1.4 s with twelve programs' extensions, in the helper; the UI
# thread handles its messages meanwhile.
if (-not $Part) { $Part = 'MEP' }
trap { PfTrap $_; continue }

Add-Type -ReferencedAssemblies System.Drawing @'
using System; using System.Text; using System.Drawing; using System.Runtime.InteropServices; using System.Security.Cryptography;
public static class RpMenu {
  [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
  struct MII { public int cbSize, fMask, fType, fState, wID; public IntPtr hSubMenu, hbmpChecked, hbmpUnchecked, dwItemData; public IntPtr dwTypeData; public int cch; public IntPtr hbmpItem; }
  [DllImport("user32.dll")] static extern IntPtr SendMessageW(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] static extern int GetMenuItemCount(IntPtr m);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern bool GetMenuItemInfoW(IntPtr m, uint item, bool byPos, ref MII info);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetMenuStringW(IntPtr m, uint id, StringBuilder s, int n, uint flags);
  [DllImport("user32.dll")] static extern bool GetMenuItemRect(IntPtr h, IntPtr m, uint i, out RC r);
  [DllImport("user32.dll")] static extern int GetMenuDefaultItem(IntPtr m, uint byPos, uint flags);
  [StructLayout(LayoutKind.Sequential)] struct RC { public int L, T, R, B; }
  // The rows of an open popup menu window: "index TAB kind TAB flags TAB icon TAB text TAB L,T,R,B".
  // kind: sep, row, sub (opens a submenu); flags: grey, checked, default, drawn (the program
  // draws the row itself: no text to read); icon: a hash of the row's first 26 pixels on
  // screen (the icon cell), or "none" when that cell is one colour.
  public static string Rows(IntPtr menuWnd) {
    IntPtr m = SendMessageW(menuWnd, 0x01E1, IntPtr.Zero, IntPtr.Zero);
    if (m == IntPtr.Zero) return "";
    var sb = new StringBuilder();
    int n = GetMenuItemCount(m); int def = GetMenuDefaultItem(m, 1, 0);
    for (int i = 0; i < n; i++) {
      var info = new MII(); info.cbSize = Marshal.SizeOf(typeof(MII)); info.fMask = 0x100 | 1 | 2 | 4 | 0x80;
      GetMenuItemInfoW(m, (uint)i, true, ref info);
      var t = new StringBuilder(512); GetMenuStringW(m, (uint)i, t, 512, 0x400);
      RC r; GetMenuItemRect(IntPtr.Zero, m, (uint)i, out r);
      bool sep = (info.fType & 0x800) != 0;
      string kind = sep ? "sep" : info.hSubMenu != IntPtr.Zero ? "sub" : "row";
      string flags = ((info.fState & 3) != 0 ? "grey " : "") + ((info.fState & 8) != 0 ? "checked " : "") + (i == def ? "default " : "") + ((info.fType & 0x100) != 0 ? "drawn " : "");
      string icon = sep ? "" : Cell(r.L, r.T, Math.Min(26, r.R - r.L), r.B - r.T);
      sb.Append(i + "\t" + kind + "\t" + flags.Trim() + "\t" + icon + "\t" + t.ToString().Replace("\t", " ~ ").Replace("&", "") + "\t" + r.L + "," + r.T + "," + r.R + "," + r.B + "\n");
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
      if (flat) return "none";
      using (var md5 = MD5.Create()) return BitConverter.ToString(md5.ComputeHash(bytes), 0, 4).Replace("-", "").ToLowerInvariant();
    }
  }
}
public static class RpTabs {
  delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr p, EnumProc f, IntPtr l);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassNameW(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] static extern IntPtr SendMessageW(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("kernel32.dll")] static extern IntPtr OpenProcess(int access, bool inherit, uint pid);
  [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr h);
  [DllImport("kernel32.dll")] static extern IntPtr VirtualAllocEx(IntPtr p, IntPtr addr, IntPtr size, int type, int protect);
  [DllImport("kernel32.dll")] static extern bool VirtualFreeEx(IntPtr p, IntPtr addr, IntPtr size, int type);
  [DllImport("kernel32.dll")] static extern bool WriteProcessMemory(IntPtr p, IntPtr addr, byte[] buf, IntPtr size, out IntPtr done);
  [DllImport("kernel32.dll")] static extern bool ReadProcessMemory(IntPtr p, IntPtr addr, byte[] buf, IntPtr size, out IntPtr done);
  // The names of a property sheet's pages, from its tab control (a 64-bit process).
  public static string Names(IntPtr sheet) {
    IntPtr tab = IntPtr.Zero;
    EnumChildWindows(sheet, (h, l) => { var s = new StringBuilder(64); GetClassNameW(h, s, 64); if (s.ToString() == "SysTabControl32") { tab = h; return false; } return true; }, IntPtr.Zero);
    if (tab == IntPtr.Zero) return "";
    int n = (int)SendMessageW(tab, 0x1304, IntPtr.Zero, IntPtr.Zero);
    uint pid; GetWindowThreadProcessId(tab, out pid);
    IntPtr p = OpenProcess(0x0438, false, pid);
    if (p == IntPtr.Zero) return n + " pages (names unreadable)";
    IntPtr mem = VirtualAllocEx(p, IntPtr.Zero, (IntPtr)1024, 0x3000, 4);
    var names = new System.Collections.Generic.List<string>();
    try {
      for (int i = 0; i < n; i++) {
        var item = new byte[40]; IntPtr done;
        BitConverter.GetBytes(1).CopyTo(item, 0);
        BitConverter.GetBytes(mem.ToInt64() + 64).CopyTo(item, 16);
        BitConverter.GetBytes(256).CopyTo(item, 24);
        WriteProcessMemory(p, mem, item, (IntPtr)40, out done);
        SendMessageW(tab, 0x133C, (IntPtr)i, mem);
        // The control may answer with a pointer of its own instead of filling ours.
        var back = new byte[40]; ReadProcessMemory(p, mem, back, (IntPtr)40, out done);
        long at = BitConverter.ToInt64(back, 16);
        var text = new byte[512]; ReadProcessMemory(p, (IntPtr)at, text, (IntPtr)512, out done);
        string t = Encoding.Unicode.GetString(text); int z = t.IndexOf('\0'); names.Add(z >= 0 ? t.Substring(0, z) : t);
      }
    } finally { VirtualFreeEx(p, mem, IntPtr.Zero, 0x8000); CloseHandle(p); }
    return string.Join(" | ", names.ToArray());
  }
}
'@

$RpOut = "$PfShots\rp-menus.tsv"
$RpPages = "$PfShots\rp-pages.tsv"
$RpEntries = "$PfShots\rp-entries.tsv"
function RpRows($h) {
  $rows = @()
  foreach ($line in ([RpMenu]::Rows($h) -split "`n")) {
    if (-not $line) { continue }
    $p = $line -split "`t"; $r = $p[5] -split ','
    $rows += [pscustomobject]@{ i = [int]$p[0]; kind = $p[1]; flags = $p[2]; icon = $p[3]; text = $p[4]; x = [int](([int]$r[0] + [int]$r[2]) / 2); y = [int](([int]$r[1] + [int]$r[3]) / 2); size = "$([int]$r[2] - [int]$r[0])x$([int]$r[3] - [int]$r[1])" }
  }
  return $rows
}
function RpSafe($s) { return (($s -replace '[^\w.-]+', '_') -replace '^_|_$', '') }
# Writes down an open menu and, row by row, the submenus it opens (three levels at most).
function RpDump($target, $path, $h, $open) {
  Start-Sleep -Milliseconds 500
  $rows = @(RpRows $h)
  $r = Rect $h
  Crop ("rp-$(RpSafe $target)-$(if ($path) { RpSafe $path } else { 'top' })") ([math]::Max(0, $r.L - 4)) ([math]::Max(0, $r.T - 4)) ($r.R - $r.L + 8) ($r.B - $r.T + 8) | Out-Null
  foreach ($row in $rows) { "$target`t$path`t$($row.i)`t$($row.kind)`t$($row.flags)`t$($row.icon)`t$($row.text)`t$($row.size)" | Add-Content $RpOut -Encoding UTF8 }
  if (@($open).Count -ge 3) { return }
  foreach ($row in @($rows | Where-Object { $_.kind -eq 'sub' -and $_.flags -notmatch 'grey' })) {
    [G]::Click($row.x, $row.y)
    $sub = $null
    for ($i = 0; $i -lt 40 -and -not $sub; $i++) { Start-Sleep -Milliseconds 100; $sub = @([W]::Tops('#32768') | Where-Object { $open -notcontains $_ }) | Select-Object -First 1 }
    $name = if ($row.text) { $row.text } else { "row $($row.i)" }
    if (-not $sub) { "$target`t$(("$path > $name").TrimStart(' >'))`t-1`tnot opened`t`t`t" | Add-Content $RpOut -Encoding UTF8; continue }
    RpDump $target (("$path > $name").TrimStart(' >')) $sub (@($open) + @($sub))
    # Left closes the submenu that is open and leaves its parent.
    [G]::Press(0x25); Start-Sleep -Milliseconds 300
  }
}
# The icon's point in its fence, by the start of its name.
function RpPt($fence, $start) {
  $it = @(@(PfJson item list --fence $fence) | Where-Object { $_ -and "$($_.name)" -like "$start*" }) | Select-Object -First 1
  if (-not $it) { Log "RpPt: nothing in '$fence' starts with '$start'"; return $null }
  return (ItemPt $fence $it.name)
}
# Selects what the target names (one icon, or two with Ctrl) and returns the point to right-click.
function RpSelect($t) {
  $p = RpPt $t.fence $t.icon
  if (-not $p) { return $null }
  [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 300
  if ($t.second) { $q = RpPt $t.fence $t.second; [G]::KeyDown(0x11); [G]::Click($q[0], $q[1]); [G]::KeyUp(0x11); Start-Sleep -Milliseconds 300; $p = $q }
  return $p
}
function RpMenuOf($t) {
  CloseMenus
  $p = RpSelect $t
  if (-not $p) { return [IntPtr]::Zero }
  [G]::RClick($p[0], $p[1])
  return (MenuWin 15)
}
function RpSheets() { return @(@(ProcTops '#32770' 'pecofence-shell') + @(ProcTops '#32770' 'pecofence') | Where-Object { [W]::Title($_) -match 'Properties$|属性$' }) }
function RpCloseSheets() { for ($i = 0; $i -lt 20 -and @(RpSheets).Count; $i++) { foreach ($w in @(RpSheets)) { [W]::PostMessageW($w, 0x10, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null }; Start-Sleep -Milliseconds 300 } }
# What is on the box now: processes, windows that show, files on the desktop.
function RpWorld() {
  $w = @{ procs = @{}; wins = @{}; files = @{} }
  foreach ($p in Get-Process) { $w.procs["$($p.Id)"] = $p.ProcessName }
  foreach ($line in ([W]::Above() -split "`n")) { if ($line) { $w.wins[$line] = 1 } }
  foreach ($f in Get-ChildItem -LiteralPath $PfDesk -Force) { $w.files[$f.Name] = 1 }
  return $w
}

Case 'setup'
CloseWindows
$svn = 'C:\Program Files\TortoiseSVN\bin\svn.exe'; $svnadmin = 'C:\Program Files\TortoiseSVN\bin\svnadmin.exe'; $git = 'C:\Program Files\Git\cmd\git.exe'
$file = DeskFile 'rp file.txt'; $ta = DeskFile 'rp two a.txt'; $tb = DeskFile 'rp two b.txt'
$folder = Join-Path $PfDesk 'rp folder'; New-Item -ItemType Directory -Force $folder | Out-Null; Set-Content "$folder\inside.txt" 'x'
$link = DeskLink 'rp link.lnk'
$zipSrc = "$PfRun\zipsrc"; New-Item -ItemType Directory -Force $zipSrc | Out-Null; Set-Content "$zipSrc\a.txt" 'a'
$zip = Join-Path $PfDesk 'rp arch.zip'; Compress-Archive -Path "$zipSrc\a.txt" -DestinationPath $zip -Force
# A Subversion working copy and a Git repository, each with one file under version control.
$wcSvn = Join-Path $PfDesk 'rp wc-svn'; $wcGit = Join-Path $PfDesk 'rp wc-git'
if (Test-Path $svn) {
  & $svnadmin create "$PfRun\rp-repo" 2>&1 | Out-Null
  & $svn checkout "file:///$("$PfRun\rp-repo" -replace '\\', '/')" $wcSvn 2>&1 | Out-Null
  Set-Content "$wcSvn\versioned.txt" 'v'; & $svn add "$wcSvn\versioned.txt" 2>&1 | Out-Null; & $svn commit $wcSvn -m 'one file' 2>&1 | Out-Null
}
if (Test-Path $git) {
  New-Item -ItemType Directory -Force $wcGit | Out-Null; Set-Content "$wcGit\tracked.txt" 't'
  & $git -C $wcGit init -q 2>&1 | Out-Null; & $git -C $wcGit add tracked.txt 2>&1 | Out-Null
  & $git -C $wcGit -c user.name=pf -c user.email=pf@example.invalid commit -q -m 'one file' 2>&1 | Out-Null
}
PfStart
Pf settings set featureTips false | Out-Null
ClearFences | Out-Null
Pf fence create --title RP --rect '300,120,700,150' | Out-Null
if (Test-Path $wcSvn) { Pf fence create --portal $wcSvn --title RPS --rect '300,300,300,150' | Out-Null }
if (Test-Path $wcGit) { Pf fence create --portal $wcGit --title RPG --rect '620,300,300,150' | Out-Null }
Start-Sleep -Seconds 2
Pf item move $file $ta $tb $folder $link $zip $wcSvn $wcGit --to RP | Out-Null
foreach ($f in 'RP', 'RPS', 'RPG') { Pf fence set $f sort name | Out-Null }
$null = PfWaitLog 'shell menu prewarmed|shell menu prewarm failed|shell menu not prewarmed' 60
Start-Sleep -Seconds 2
$Targets = @(
  @{ name = 'file'; fence = 'RP'; icon = 'rp file' }, @{ name = 'folder'; fence = 'RP'; icon = 'rp folder' },
  @{ name = 'shortcut'; fence = 'RP'; icon = 'rp link' }, @{ name = 'zip'; fence = 'RP'; icon = 'rp arch' },
  @{ name = 'two files'; fence = 'RP'; icon = 'rp two a'; second = 'rp two b' },
  @{ name = 'svn working copy'; fence = 'RP'; icon = 'rp wc-svn' }, @{ name = 'git repository'; fence = 'RP'; icon = 'rp wc-git' },
  @{ name = 'svn file'; fence = 'RPS'; icon = 'versioned' }, @{ name = 'git file'; fence = 'RPG'; icon = 'tracked' }
)
$have = @($Targets | Where-Object { RpPt $_.fence $_.icon })
Check 'the targets are in their fences' ($have.Count -ge 5) "there: $(($have | ForEach-Object { $_.name }) -join ', ') of $($Targets.Count); svn.exe $(Test-Path $svn), git.exe $(Test-Path $git)"
$Targets = $have
Shot 'rp-fences'

if ($Part -match 'M') {
  Case 'M the menus, row by row'
  foreach ($t in $Targets) {
    # Twice: the first menu of a kind can lack what a program adds late; the second is written down.
    $m = RpMenuOf $t; Start-Sleep -Milliseconds 1500; CloseMenus; Start-Sleep -Milliseconds 800
    $m = RpMenuOf $t
    if ($m -eq [IntPtr]::Zero) { Check "M the menu of $($t.name) opens" $false 'no menu'; continue }
    RpDump $t.name '' $m @($m)
    CloseMenus; Start-Sleep -Milliseconds 500
  }
  $lines = @(Get-Content $RpOut -Encoding UTF8 -ErrorAction SilentlyContinue)
  Check 'M the menus are written down' ($lines.Count -gt 50) "$($lines.Count) rows of $($Targets.Count) targets"
}

if ($Part -match 'P') {
  Case 'P the pages of 属性'
  foreach ($t in $Targets) {
    RpCloseSheets
    $p = RpSelect $t
    if (-not $p) { continue }
    Chord 0x12 0x0D
    $s = @(); for ($i = 0; $i -lt 60 -and -not $s.Count; $i++) { Start-Sleep -Milliseconds 250; $s = @(RpSheets) }
    Start-Sleep -Milliseconds 2500
    $tabs = ''; $proc = ''
    if ($s.Count) {
      $proc = [W]::ProcOf($s[0])
      $tabs = [RpTabs]::Names($s[0])
      $r = Rect $s[0]; Crop "rp-pages-$(RpSafe $t.name)" $r.L $r.T ($r.R - $r.L) ($r.B - $r.T) | Out-Null
    }
    "$($t.name)`t$proc`t$tabs" | Add-Content $RpPages -Encoding UTF8
    Check "P 属性 of $($t.name) opens with its pages" ($s.Count -eq 1 -and $tabs) "sheets $($s.Count) of $proc; pages: $tabs"
    RpCloseSheets
  }
}

if ($Part -match 'E') {
  Case 'E one entry of each program, once'
  # program, target, the rows to choose (regular expressions, a submenu's row after its parent),
  # what counts as the entry having run (a new process, window or desktop file), and the
  # processes it starts, which are ended afterwards by these names.
  $Entries = @(
    @{ program = '7-Zip'; target = 'file'; rows = @('^7-Zip$', '^Add to "rp file\.zip"$'); effect = '^file rp file\.zip$'; ends = '^7zG$' },
    @{ program = 'WinRAR'; target = 'file'; rows = @('^WinRAR$', '^添加到 "rp file\.rar"'); effect = '^file rp file\.rar$'; ends = '^WinRAR$' },
    @{ program = 'Bandizip'; target = 'file'; rows = @('^Compress to "rp file\.7z"$'); effect = '^file rp file\.7z$'; ends = '^Bandizip$' },
    @{ program = 'TortoiseSVN'; target = 'file'; rows = @('^TortoiseSVN$', '^About$'); effect = '^process TortoiseProc$'; ends = '^TortoiseProc$' },
    @{ program = 'TortoiseGit'; target = 'file'; rows = @('^TortoiseGit$', '^About$'); effect = '^process TortoiseGitProc$'; ends = '^TortoiseGitProc$' },
    @{ program = 'Git for Windows'; target = 'folder'; rows = @('^Open Git Bash here$'); effect = '^process mintty$'; ends = '^(git-bash|mintty|bash)$' },
    @{ program = 'Notepad++'; target = 'file'; rows = @('^Edit with Notepad\+\+$'); effect = '^process notepad\+\+$'; ends = '^notepad\+\+$' },
    @{ program = 'Visual Studio Code'; target = 'file'; rows = @('^Open with Code$'); effect = '^window Code \| Chrome_WidgetWin_1 \| .*Visual Studio Code'; ends = '^Code$' },
    @{ program = 'PowerToys PowerRename'; target = 'file'; rows = @('^Rename with PowerRename$'); effect = '^process PowerToys\.PowerRename$'; ends = '^PowerToys\.PowerRename$' },
    @{ program = 'PowerToys File Locksmith'; target = 'file'; rows = @('^Unlock with File Locksmith$'); effect = '^process PowerToys\.FileLocksmithUI$'; ends = '^PowerToys\.FileLocksmithUI$' },
    @{ program = 'Baidu Netdisk'; target = 'file'; rows = @('^上传到百度网盘$'); effect = '^process BaiduNetdisk$'; ends = '^(BaiduNetdisk.*|YunDetectService|baidunetdiskrender)$' }
  )
  foreach ($e in $Entries) {
    $t = @($Targets | Where-Object { $_.name -eq $e.target }) | Select-Object -First 1
    if (-not $t) { continue }
    $before = RpWorld
    $m = RpMenuOf $t; Start-Sleep -Milliseconds 700
    $open = @($m); $chosen = @(); $ok = ($m -ne [IntPtr]::Zero)
    foreach ($rx in $e.rows) {
      if (-not $ok) { break }
      $row = @(RpRows $open[-1] | Where-Object { $_.text -match $rx }) | Select-Object -First 1
      if (-not $row) { $ok = $false; $chosen += "no row matches $rx among: $((@(RpRows $open[-1]) | Where-Object { $_.text } | ForEach-Object { $_.text }) -join ' / ')"; break }
      $chosen += $row.text
      [G]::Click($row.x, $row.y); Start-Sleep -Milliseconds 700
      $sub = @([W]::Tops('#32768') | Where-Object { $open -notcontains $_ }) | Select-Object -First 1
      if ($sub) { $open += $sub }
    }
    # Up to 20 s for what the entry starts, then 3 s more for a second copy of it.
    $new = @(); for ($i = 0; $i -lt 40; $i++) {
      Start-Sleep -Milliseconds 500
      $now = RpWorld
      $new = @(@($now.procs.Keys | Where-Object { -not $before.procs.ContainsKey($_) } | ForEach-Object { "process $($now.procs[$_])" }) +
        @($now.wins.Keys | Where-Object { -not $before.wins.ContainsKey($_) } | ForEach-Object { "window $_" }) +
        @($now.files.Keys | Where-Object { -not $before.files.ContainsKey($_) } | ForEach-Object { "file $_" }))
      if (@($new | Where-Object { $_ -match $e.effect }).Count) { break }
    }
    Start-Sleep -Seconds 3
    $now = RpWorld
    $new = @(@($now.procs.Keys | Where-Object { -not $before.procs.ContainsKey($_) } | ForEach-Object { "process $($now.procs[$_])" }) +
      @($now.wins.Keys | Where-Object { -not $before.wins.ContainsKey($_) } | ForEach-Object { "window $_" }) +
      @($now.files.Keys | Where-Object { -not $before.files.ContainsKey($_) } | ForEach-Object { "file $_" }))
    $hits = @($new | Where-Object { $_ -match $e.effect })
    Shot "rp-entry-$(RpSafe $e.program)"
    "$($e.program)`t$($e.target)`t$($chosen -join ' > ')`t$($hits.Count)`t$(($new | Sort-Object) -join ' ; ')" | Add-Content $RpEntries -Encoding UTF8
    Check "E $($e.program): its entry runs once" ($ok -and $hits.Count -eq 1) "chosen: $($chosen -join ' > '); counted: $($hits -join ' ; '); all new: $(($new | Sort-Object) -join ' ; ')"
    # What it started goes again: the new processes by their ids, the new files by their names.
    CloseMenus
    foreach ($id in @($now.procs.Keys | Where-Object { -not $before.procs.ContainsKey($_) -and $now.procs[$_] -match $e.ends })) { Stop-Process -Id ([int]$id) -Force -ErrorAction SilentlyContinue }
    foreach ($f in @($now.files.Keys | Where-Object { -not $before.files.ContainsKey($_) })) { Remove-Item -LiteralPath (Join-Path $PfDesk $f) -Recurse -Force -ErrorAction SilentlyContinue }
    Start-Sleep -Seconds 2
  }
}

Case 'cleanup'
CloseMenus; RpCloseSheets
PfQuit
foreach ($d in $wcSvn, $wcGit, $folder) { Remove-Item -LiteralPath $d -Recurse -Force -ErrorAction SilentlyContinue }
Check 'the test files are gone' (-not (Test-Path $wcSvn) -and -not (Test-Path $wcGit) -and -not (Test-Path $folder)) ''
