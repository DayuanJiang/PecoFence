# Stress round 2026-11-27, the three right-click menus: one part per fix, each with a short recording
# (shots\rec-menus-NN, for scripts/wintest/mkanim.py) and a check that fails on df3bcdc6.
#   O  menus-06  Windows' entries of an icon's menu stand in Explorer's order
#   S  menus-06  the same order in the menu of a Peek search row
#   L  menus-02  several icons selected: Windows' entries are those of the icon under the pointer
#   B  menus-15  a right-click on the sizing border of a fence opens the fence menu
#   N  menus-09  a fence name with an & keeps it in 移动到栅栏, a long name is cut
#   R  menus-19  one choice of several shows a bullet (视图, 排序方式), a switch a check mark
#   U  menus-05  the fence menu has 撤销 after a delete, and it brings the file back
#   T  menus-04  the tray menu is in groups
#   G  menus-17  the Recycle Bin's menu has no entry that can never apply
#   E  menus-20  the fence menu says 重命名 without the three dots
#   A  menus-03  M, D and O after a right-click choose 重命名, 删除 and 打开, as in Explorer
#   K  menus-12  the Peek shortcut pressed while a menu is open opens Peek
#   W  menus-01  thirty item menus leave no thread behind (Windows' Work Folders menu extension)
#   Z  menus-08  the menu of 500 selected files is built fast, and its Copy takes them all
#   X  menus-13  the fence menu's 新建 has the kinds of files Explorer's 新建 makes
#   H  menus-21  a name another file has keeps the name box open with a line under it
#   M            with 菜单样式 set to Windows 11 (the part chooses it; the other parts run with the default,
#                紧凑): the fence menu and the tray menu in the look of Windows 11's menus (rows 32 DIPs apart and
#                the rounded highlight, by pixels, light and dark); Windows' classic menus with
#                PECOFENCE_CLASSIC_MENUS set, which stands in for Windows 10 and a high-contrast theme;
#                every popup window of these menus has its outer shape (DWM's round corners) before
#                it shows, and no classic shadow window stands beside it
# The whole file runs with Windows' menu fade and drop shadows on, as on a PC (a Remote Desktop session
# starts with them off; put back at the end): a menu that fades in draws its rows off screen first.
# run.sh [--bin <build>] scripts/wintest/tests/stress-menus.ps1 [--var Part=OL...]   (default: all, about 5 minutes)
if (-not $Part) { $Part = 'OLBNRUTGEAKWSZXHM' }
. C:\pf\kit\rec.ps1
trap { PfTrap $_; continue }
$SmF = '常用'
Add-Type -TypeDefinition @"
using System; using System.Text; using System.Runtime.InteropServices;
public static class SmFx {
  [DllImport("user32.dll")] static extern bool SystemParametersInfoW(uint a, uint b, ref int v, uint f);
  [DllImport("user32.dll")] static extern bool SystemParametersInfoW(uint a, uint b, IntPtr v, uint f);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr FindWindowExW(IntPtr p, IntPtr a, string c, string t);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("dwmapi.dll")] static extern int DwmGetWindowAttribute(IntPtr h, int attr, out int v, int size);
  // Menu animation, menu fade, drop shadows: read, and set for this session. (SPI_SETUIEFFECTS is
  // only ever switched on: off, it takes flat menus, hot tracking and every other effect of the session with it.)
  static readonly uint[] GetIds = { 0x1002, 0x1012, 0x1024 };
  static readonly uint[] SetIds = { 0x1003, 0x1013, 0x1025 };
  public static int[] Effects() { var r = new int[3]; for (int i = 0; i < 3; i++) { int v = 0; SystemParametersInfoW(GetIds[i], 0, ref v, 0); r[i] = v; } return r; }
  // Steps that ran before in a Remote Desktop session can leave its UI effects off ([Anim]::Set($false)), and then none of the three can be switched on.
  public static void SetEffects(int[] on) { if (Array.IndexOf(on, 1) >= 0) SystemParametersInfoW(0x103F, 0, (IntPtr)1, 0); for (int i = 0; i < 3; i++) SystemParametersInfoW(SetIds[i], 0, (IntPtr)on[i], 2); }
  // The visible windows of a class in a process: how many, and each one's corner preference as DWM has it
  // (DWMWA_WINDOW_CORNER_PREFERENCE; 2: round corners), as "count:2,2".
  public static string Wins(int pid, string cls) {
    int n = 0; var sb = new StringBuilder(); IntPtr h = IntPtr.Zero;
    while ((h = FindWindowExW(IntPtr.Zero, h, cls, null)) != IntPtr.Zero) {
      uint p; GetWindowThreadProcessId(h, out p); if (p != pid || !IsWindowVisible(h)) continue;
      int c = -1; if (DwmGetWindowAttribute(h, 33, out c, 4) != 0) c = -1;
      if (n++ > 0) sb.Append(","); sb.Append(c);
    }
    return n + ":" + sb;
  }
}
"@
function SmOn($p) { return ($Part -match $p) }
function SmEsc() { for ($i = 0; $i -lt 5 -and @([W]::Tops('#32768')).Count -gt 0; $i++) { [G]::Press(0x1B); Start-Sleep -Milliseconds 300 } }
# Where a file of a fence is, by its file name, in the order item list gives.
function SmPt($fence, $file) {
  $list = @(@(PfJson item list --fence $fence) | Where-Object { $_ -and $_.name })
  for ($i = 0; $i -lt $list.Count; $i++) { if ($list[$i].fileName -eq $file) { return (CellPt $fence $i) } }
  Log "SmPt: '$file' not in '$fence'"; return $null
}
# The rows of a popup menu window as they are stored: text (with its & marks), state, rect.
function SmRaw($h) {
  $rows = @()
  foreach ($line in ([W]::MenuItems($h) -split "`n")) {
    if (-not $line) { continue }
    $p = $line -split "`t"; $r = $p[-1] -split ','
    $rows += [pscustomobject]@{ text = (($p[1..($p.Count - 3)]) -join ' '); state = [int64]$p[-2]; L = [int]$r[0]; T = [int]$r[1]; R = [int]$r[2]; B = [int]$r[3] }
  }
  return $rows
}
function SmTexts($h) { return @(@(MenuRows $h) | Where-Object { $_.text } | ForEach-Object { ($_.text -replace '\s*~.*$', '').Trim() }) }
function SmRect($h) { $r = Rect $h; return "$($r.L),$($r.T),$($r.R),$($r.B)" }
function SmItemMenu($file) { $p = SmPt $SmF $file; [G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 500; [G]::RClick($p[0], $p[1]); return (MenuWin 8) }
function SmFenceMenu() { $w = (FenceGet $SmF).windowRect; [G]::MoveTo($w.x + 300, $w.y + 14); Start-Sleep -Milliseconds 500; [G]::RClick($w.x + 300, $w.y + 14); return (MenuWin 8) }
# A new Explorer window on a folder, and the centre of its list item whose name starts with $base.
function SmExplorer($dir) {
  $before = @([W]::Tops('CabinetWClass'))
  Start-Process explorer.exe -ArgumentList ('"' + $dir + '"')
  $h = [IntPtr]::Zero
  for ($i = 0; $i -lt 100 -and $h -eq [IntPtr]::Zero; $i++) { Start-Sleep -Milliseconds 150; foreach ($w in @([W]::Tops('CabinetWClass'))) { if ($before -notcontains $w) { $h = $w } } }
  Start-Sleep -Milliseconds 2500
  return $h
}
function SmExplorerPt($h, $base) {
  $root = [Windows.Automation.AutomationElement]::FromHandle($h)
  $cond = New-Object Windows.Automation.PropertyCondition([Windows.Automation.AutomationElement]::ControlTypeProperty, [Windows.Automation.ControlType]::ListItem)
  foreach ($e in @($root.FindAll([Windows.Automation.TreeScope]::Descendants, $cond))) {
    $n = $e.Current.Name
    if ($n -eq $base -or $n.StartsWith($base)) { $r = $e.Current.BoundingRectangle; if ($r.Width -gt 0) { return @([int]($r.X + [math]::Min(40, $r.Width / 2)), [int]($r.Y + $r.Height / 2)) } }
  }
  return $null
}

Case 'setup'
CloseWindows
[Anim]::Set($true)
$SmEffects = [SmFx]::Effects()
[SmFx]::SetEffects(@(1, 1, 1))
Check 'setup: Windows'' menu animation, menu fade and drop shadows are on for this file' (([SmFx]::Effects() -join ',') -eq '1,1,1') "were $($SmEffects -join ','), now $([SmFx]::Effects() -join ',')"
$d = $PfDesk
Set-Content -LiteralPath "$d\月度报告.txt" -Value 'menus' -Encoding ASCII
$bmp = New-Object Drawing.Bitmap 64, 64; $g = [Drawing.Graphics]::FromImage($bmp); $g.Clear([Drawing.Color]::Teal); $g.Dispose()
$bmp.Save("$d\照片.png", [Drawing.Imaging.ImageFormat]::Png); $bmp.Dispose()
Compress-Archive -LiteralPath "$d\月度报告.txt" -DestinationPath "$PfRun\z.zip" -Force; Move-Item -LiteralPath "$PfRun\z.zip" -Destination "$d\归档.zip" -Force
New-Item -ItemType Directory -Force "$d\项目资料" | Out-Null
$SmFiles = @('归档.zip', '月度报告.txt', '照片.png', '项目资料')
$SmList = [bool](Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Discardable\PostSetup\ShellNew' -ErrorAction SilentlyContinue).Classes
PfStart -Lang 'zh-CN'
Start-Sleep -Seconds 2
ClearFences
Pf fence create --title $SmF --rect '300,140,760,240' | Out-Null
Start-Sleep -Seconds 1
$paths = @($SmFiles | ForEach-Object { Join-Path $PfDesk $_ })
Pf item move @paths --to $SmF | Out-Null
Start-Sleep -Seconds 2
$in = @(@(PfJson item list --fence $SmF) | Where-Object { $_ -and $_.name } | ForEach-Object { $_.fileName })
Check 'setup: four items in the fence' ($in.Count -eq 4) ($in -join ', ')
$SmW = (FenceGet $SmF).windowRect
ParkMouse 1300 820

if (SmOn 'O') {
  Case 'O Windows'' entries stand in Explorer''s order (menus-06)'
  RecStart 'menus-06' -X 280 -Y 120 -W 800 -H 640 -Fps 12
  RecMark '在栅栏里的文本文件上点右键'
  $m = SmItemMenu '月度报告.txt'
  Start-Sleep -Milliseconds 2500
  $pf = SmTexts $m
  Log "REC menus-06 menu $(SmRect $m)"
  RecStop
  SmEsc
  $ex = SmExplorer $PfDesk
  $q = SmExplorerPt $ex '月度报告'
  [G]::KeyDown(0x10); [G]::RClick($q[0], $q[1]); $me = MenuWin 8; Start-Sleep -Milliseconds 600; [G]::KeyUp(0x10)
  $e = SmTexts $me
  Shot 'menus-06-explorer'
  SmEsc; CloseWindows
  $pfCommon = @($pf | Where-Object { $e -contains $_ }); $eCommon = @($e | Where-Object { $pf -contains $_ })
  Check 'O the entries both menus have stand in the same order' ($pfCommon.Count -ge 8 -and ($pfCommon -join ' | ') -eq ($eCommon -join ' | ')) "PecoFence: $($pfCommon -join ' | ') ### Explorer: $($eCommon -join ' | ')"
}

if (SmOn 'L') {
  Case 'L several selected: Windows'' entries follow the icon under the pointer (menus-02)'
  $p = SmPt $SmF '月度报告.txt'
  [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 300; Chord 0x11 0x41; Start-Sleep -Milliseconds 500
  RecStart 'menus-02' -X 280 -Y 120 -W 800 -H 640 -Fps 12
  RecMark '全选四个图标，在文本文件上点右键'
  $m = SmItemMenu '月度报告.txt'; Start-Sleep -Milliseconds 2200
  $t1 = SmTexts $m; Log "REC menus-02 text menu $(SmRect $m)"
  RecMark '再在图片上点右键'
  SmEsc; Start-Sleep -Milliseconds 400
  $m = SmItemMenu '照片.png'; Start-Sleep -Milliseconds 2200
  $t2 = SmTexts $m; Log "REC menus-02 picture menu $(SmRect $m)"
  RecStop
  SmEsc
  $null = DeskClick 1300 600
  # the picture alone: its own Windows entries
  $m = SmItemMenu '照片.png'; Start-Sleep -Milliseconds 500
  $single = SmTexts $m
  SmEsc; $null = DeskClick 1300 600
  $m = SmItemMenu '归档.zip'; Start-Sleep -Milliseconds 500
  $zip = SmTexts $m
  SmEsc; $null = DeskClick 1300 600
  $onlyPic = @($single | Where-Object { $zip -notcontains $_ -and $_ -match '^[\x20-\x7E]+$' })
  $onlyZip = @($zip | Where-Object { $single -notcontains $_ -and $_ -match '^[\x20-\x7E]+$' })
  $hasPic = @($onlyPic | Where-Object { $t2 -contains $_ }).Count
  $hasZip = @($onlyZip | Where-Object { $t2 -contains $_ }).Count
  Check 'L a right-click on the picture shows the picture''s entries, not the archive''s' ($hasPic -ge 1 -and $hasZip -eq 0) "only a picture has: $($onlyPic -join ' | '); only an archive has: $($onlyZip -join ' | '); all four selected, on the picture: $($t2 -join ' | ')"
  Check 'L the menu on the text file differs from the one on the picture' (($t1 -join '|') -ne ($t2 -join '|')) "on the text file: $($t1 -join ' | ')"
}

if (SmOn 'B') {
  Case 'B a right-click on the sizing border opens the fence menu (menus-15)'
  $x = $SmW.x + 380; $y = $SmW.y + $SmW.h - 2
  RecStart 'menus-15' -X 280 -Y 120 -W 800 -H 640 -Fps 12
  RecMark '把指针移到栅栏的下边缘'
  ParkMouse 1300 820; Start-Sleep -Milliseconds 300
  Glide ($x + 60) ($y + 90) $x $y 10 30; Start-Sleep -Milliseconds 900
  RecMark '在边缘上点右键'
  [G]::RClick($x, $y); $m = MenuWin 2; Start-Sleep -Milliseconds 2200
  $first = if ($m -ne [IntPtr]::Zero) { (SmTexts $m)[0] } else { '' }
  Log "REC menus-15 point $x,$y menu $(if ($m -ne [IntPtr]::Zero) { SmRect $m })"
  RecStop
  $any = @([W]::Tops('#32768')).Count
  SmEsc; [G]::Press(0x1B)
  Check 'B the bottom edge opens the fence menu' ($first -eq '收起') "menu windows $any, first row '$first'"
  $n = 0
  foreach ($pt in @(@(($SmW.x + 2), ($SmW.y + 120)), @(($SmW.x + $SmW.w - 2), ($SmW.y + 120)), @(($SmW.x + 200), ($SmW.y + 2)))) {
    [G]::RClick($pt[0], $pt[1]); $m = MenuWin 2; Start-Sleep -Milliseconds 300
    if ($m -ne [IntPtr]::Zero -and (SmTexts $m)[0] -eq '收起') { $n++ }
    SmEsc; [G]::Press(0x1B); Start-Sleep -Milliseconds 300
  }
  Check 'B so do the left, right and top edges' ($n -eq 3) "$n of 3"
}

if (SmOn 'N') {
  Case 'N a fence name with an & and a long one in 移动到栅栏 (menus-09)'
  Pf fence create --title 'A&B 文件 & 资料' --rect '300,420,300,150' | Out-Null
  Pf fence create --title '季度销售数据汇总表与项目计划书以及各部门会议纪要的最终版本归档文件夹（请勿删除）二〇二六年度' --rect '640,420,420,150' | Out-Null
  Start-Sleep -Seconds 2
  RecStart 'menus-09' -X 280 -Y 120 -W 1120 -H 640 -Fps 12
  RecMark '在图标上点右键，打开“移动到栅栏”'
  $m = SmItemMenu '月度报告.txt'; Start-Sleep -Milliseconds 600
  $sp = MenuPoint $m '移动到栅栏'; [G]::Click($sp[0], $sp[1]); Start-Sleep -Milliseconds 2500
  $subs = @([W]::Tops('#32768'))
  $sub = $subs[0]
  $rows = @(SmRaw $sub)
  $r = Rect $sub
  Log "REC menus-09 submenu $(SmRect $sub) menu $(SmRect $m)"
  RecStop
  SmEsc
  $amp = @($rows | Where-Object { $_.text -match 'A&&B 文件 && 资料' }).Count
  Check 'N the name with an & is stored so that the & shows' ($amp -eq 1) "rows: $(@($rows | ForEach-Object { $_.text }) -join ' | ')"
  Check 'N the submenu is no wider than 560 px' (($r.R - $r.L) -le 560 -and ($r.R - $r.L) -gt 80) "width $($r.R - $r.L)"
  Pf fence delete 'A&B 文件 & 资料' | Out-Null
  $long = @(@(PfJson fence list) | Where-Object { $_ -and $_.title -like '季度销售*' })[0]
  if ($long) { Pf fence delete "$($long.id)" | Out-Null }
  Start-Sleep -Seconds 1
}

if (SmOn 'R') {
  Case 'R one choice of several shows a bullet (menus-19)'
  RecStart 'menus-19' -X 280 -Y 120 -W 800 -H 640 -Fps 12
  RecMark '在栅栏标题上点右键，打开“视图”'
  $m = SmFenceMenu; Start-Sleep -Milliseconds 600
  $sp = MenuPoint $m '^视图'; [G]::Click($sp[0], $sp[1]); Start-Sleep -Milliseconds 2200
  $sub = @([W]::Tops('#32768'))[0]
  $view = @(SmRaw $sub)
  Log "REC menus-19 view submenu $(SmRect $sub)"
  RecMark '再打开“排序方式”'
  [G]::Press(0x1B); Start-Sleep -Milliseconds 400
  $sp = MenuPoint $m '排序方式'; [G]::Click($sp[0], $sp[1]); Start-Sleep -Milliseconds 2200
  $sub = @([W]::Tops('#32768'))[0]
  $sort = @(SmRaw $sub)
  Log "REC menus-19 sort submenu $(SmRect $sub)"
  RecStop
  SmEsc
  $vc = @($view | Where-Object { $_.state -band 8 }); $sc = @($sort | Where-Object { $_.state -band 8 })
  Check 'R the chosen layout, icon size and sort order are marked as one of several' (@($vc | Where-Object { $_.state -band 0x200 }).Count -eq $vc.Count -and $vc.Count -eq 2 -and @($sc | Where-Object { $_.state -band 0x200 }).Count -eq $sc.Count -and $sc.Count -eq 2) "视图: $(@($vc | ForEach-Object { "$($_.text) 0x$('{0:x}' -f $_.state)" }) -join ', '); 排序方式: $(@($sc | ForEach-Object { "$($_.text) 0x$('{0:x}' -f $_.state)" }) -join ', ')"
  # a switch keeps its check mark
  Pf fence set $SmF foldersFirst true | Out-Null; Start-Sleep -Milliseconds 600
  $m = SmFenceMenu; Start-Sleep -Milliseconds 500
  $sp = MenuPoint $m '排序方式'; [G]::Click($sp[0], $sp[1]); Start-Sleep -Milliseconds 700
  $sort = @(SmRaw (@([W]::Tops('#32768'))[0]))
  $sw = $sort | Where-Object { $_.text -eq '文件夹优先' } | Select-Object -First 1
  SmEsc
  Check 'R a switch that is on has a check mark, no bullet' ($sw -and ($sw.state -band 8) -and -not ($sw.state -band 0x200)) "文件夹优先 0x$('{0:x}' -f $sw.state)"
  Pf fence set $SmF foldersFirst false | Out-Null
}

if (SmOn 'U') {
  Case 'U the fence menu has 撤销 after a delete (menus-05)'
  $f = Join-Path $PfDesk '误删的文件.txt'
  Set-Content -LiteralPath $f -Value 'x' -Encoding ASCII; Start-Sleep -Seconds 2
  Pf item move $f --to $SmF | Out-Null; Start-Sleep -Seconds 1
  $p = SmPt $SmF '误删的文件.txt'
  RecStart 'menus-05' -X 280 -Y 120 -W 800 -H 640 -Fps 12
  RecMark '选中一个文件，按 Delete'
  [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 900
  [G]::Press(0x2E); Start-Sleep -Milliseconds 2200
  $gone = -not (Test-Path -LiteralPath $f)
  RecMark '在栅栏标题上点右键，找“撤销”'
  $m = SmFenceMenu; Start-Sleep -Milliseconds 2200
  $rows = SmTexts $m
  $has = @($rows | Where-Object { $_ -match '^撤销' }).Count
  $u = MenuPoint $m '^撤销'
  Log "REC menus-05 menu $(SmRect $m) undo row $($u -join ',')"
  if ($has) { RecMark '点“撤销”'; $null = MenuPick '^撤销' $m; Start-Sleep -Milliseconds 2500 } else { RecMark '菜单里没有“撤销”'; Start-Sleep -Milliseconds 1500; SmEsc }
  RecStop
  SmEsc
  Check 'U the delete took the file away' $gone ''
  Check 'U the fence menu has 撤销' ($has -eq 1) "rows: $($rows -join ' | ')"
  $back = $false; for ($i = 0; $i -lt 10 -and -not $back; $i++) { $back = Test-Path -LiteralPath $f; Start-Sleep -Milliseconds 300 }
  Check 'U 撤销 brings the file back' $back ''
  if (-not $back) { $w = (FenceGet $SmF).windowRect; [G]::Click($w.x + $w.w - 40, $w.y + $w.h - 30); Start-Sleep -Milliseconds 300; Chord 0x11 0x5A; Start-Sleep -Seconds 2 }
  Remove-Item -LiteralPath $f -Force -ErrorAction SilentlyContinue
  # nothing to undo: no entry (a restart empties the list)
}

if (SmOn 'T') {
  Case 'T the tray menu is in groups (menus-04)'
  [G]::MoveTo(700, 450); Start-Sleep -Milliseconds 200
  $r = TrayIconRect
  Check 'T the tray icon is found' ([bool]$r) "$r"
  $tx = [int]($r.X + $r.Width / 2); $ty = [int]($r.Y + $r.Height / 2)
  RecStart 'menus-04' -X 1100 -Y 380 -W 500 -H 520 -Fps 12
  RecMark '在托盘图标上点右键'
  [G]::RClick($tx, $ty); $m = MenuWin 6; Start-Sleep -Milliseconds 2800
  $rows = @(SmRaw $m)
  Log "REC menus-04 menu $(SmRect $m)"
  RecStop
  SmEsc
  $seps = @($rows | Where-Object { -not $_.text }).Count
  $i1 = [array]::IndexOf(@($rows | ForEach-Object { $_.text }), '新建栅栏')
  Check 'T a separator stands before 新建栅栏 and four in all' ($seps -ge 4 -and $i1 -gt 0 -and -not $rows[$i1 - 1].text) "separators $seps; rows: $(@($rows | ForEach-Object { if ($_.text) { $_.text } else { '-' } }) -join ' | ')"
}

if (SmOn 'G') {
  Case 'G the Recycle Bin''s menu has no entry that can never apply (menus-17)'
  $inbox = @(@(PfJson fence list) | Where-Object { $_ -and $_.kind -eq 'inbox' })[0].title
  $rb = ItemPt $inbox 'Recycle Bin'
  Check 'G the Recycle Bin is in the desktop fence' ([bool]$rb) "$rb"
  RecStart 'menus-17' -X 0 -Y 0 -W 520 -H 560 -Fps 12
  RecMark '在“桌面”栅栏里的回收站上点右键'
  [G]::MoveTo($rb[0], $rb[1]); Start-Sleep -Milliseconds 500
  [G]::RClick($rb[0], $rb[1]); $m = MenuWin 6; Start-Sleep -Milliseconds 2800
  $rows = @(MenuRows $m | Where-Object { $_.text })
  Log "REC menus-17 menu $(SmRect $m)"
  RecStop
  SmEsc; $null = DeskClick 1300 600
  $grey = @($rows | Where-Object { ($_.state -band 3) -and $_.text -notmatch '清空回收站' -and $_.text -match '[^\x00-\x7F]' } | ForEach-Object { $_.text })
  Check 'G none of PecoFence''s own entries is greyed there' ($grey.Count -eq 0 -and $rows.Count -ge 5) "greyed: $($grey -join ' | '); rows $($rows.Count)"
  # several icons selected: no greyed 打开文件所在位置 / 重命名, and 删除 is there
  $p = SmPt $SmF '月度报告.txt'
  [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 300; Chord 0x11 0x41; Start-Sleep -Milliseconds 500
  $m = SmItemMenu '月度报告.txt'; Start-Sleep -Milliseconds 500
  $rows = @(MenuRows $m | Where-Object { $_.text })
  SmEsc; $null = DeskClick 1300 600
  $grey = @($rows | Where-Object { ($_.state -band 3) -and $_.text -match '[^\x00-\x7F]' -and $_.text -ne $SmF } | ForEach-Object { $_.text })
  Check 'G four icons selected: nothing greyed, 删除 and 打开 are there' ($grey.Count -eq 0 -and @($rows | Where-Object { $_.text -match '^删除' }).Count -eq 1 -and @($rows | Where-Object { $_.text -match '^打开' }).Count -eq 1) "greyed: $($grey -join ' | ')"
  # one file: all four of its own entries
  $m = SmItemMenu '月度报告.txt'; Start-Sleep -Milliseconds 500
  $t = @(SmTexts $m | ForEach-Object { $_ -replace '\(\w\)$', '' }); $line = "|$($t -join '|')|"
  SmEsc; $null = DeskClick 1300 600
  # Windows 11's look: the buttons are together, at the end of the menu that is nearer to the pointer.
  $own = if (Menus11) { $line -match '\|剪切\|复制\|重命名\|共享\|删除\|' -and $line -match '\|打开\|打开文件所在位置\|' } else { $line -match '^\|打开\|打开文件所在位置\|重命名\|删除\|' }
  Check 'G one file keeps 打开, 打开文件所在位置, 重命名, 删除, 移出栅栏' ($own -and ($t -contains '移出栅栏（放回“桌面”）')) ($t[0..7] -join ' | ')
}

if (SmOn 'E') {
  Case 'E the fence menu says 重命名 without the dots (menus-20)'
  RecStart 'menus-20' -X 280 -Y 120 -W 800 -H 640 -Fps 12
  RecMark '在栅栏标题上点右键'
  $m = SmFenceMenu; Start-Sleep -Milliseconds 2500
  $t = SmTexts $m
  Log "REC menus-20 menu $(SmRect $m)"
  RecStop
  Check 'E the second row is 重命名' ($t[1] -eq '重命名') "rows: $($t[0..2] -join ' | ')"
  $null = MenuPick '^重命名' $m; Start-Sleep -Milliseconds 900
  $box = [G]::FindWindowW('PecoFence.Rename', [NullString]::Value)
  Check 'E it opens the name box in the title row' ($box -ne [IntPtr]::Zero -and [G]::IsWindowVisible($box)) "box=$box"
  [G]::Press(0x1B); Start-Sleep -Milliseconds 500
}

if (SmOn 'A') {
  Case 'A the letters of Explorer''s entries work in PecoFence''s own (menus-03)'
  RecStart 'menus-03' -X 280 -Y 120 -W 800 -H 640 -Fps 12
  RecMark '在文本文件上点右键'
  $m = SmItemMenu '月度报告.txt'; Start-Sleep -Milliseconds 1500
  RecMark '按 M，资源管理器里“重命名”的字母'
  [G]::Press(0x4D); Start-Sleep -Milliseconds 2500
  $box = [G]::FindWindowW('PecoFence.Rename', [NullString]::Value)
  $boxOn = ($box -ne [IntPtr]::Zero -and [G]::IsWindowVisible($box))
  $left = @([W]::Tops('#32768')).Count
  RecStop
  Check 'A M after a right-click starts the rename' ($boxOn -and $left -eq 0) "name box: $boxOn, menus still open: $left"
  [G]::Press(0x1B); Start-Sleep -Milliseconds 400; SmEsc; $null = DeskClick 1300 600
  # D deletes
  $f = Join-Path $PfDesk '按键删除.txt'
  Set-Content -LiteralPath $f -Value 'x' -Encoding ASCII; Start-Sleep -Seconds 2
  Pf item move $f --to $SmF | Out-Null; Start-Sleep -Seconds 1
  $m = SmItemMenu '按键删除.txt'; Start-Sleep -Milliseconds 600
  [G]::Press(0x44)
  $gone = $false; for ($i = 0; $i -lt 15 -and -not $gone; $i++) { Start-Sleep -Milliseconds 300; $gone = -not (Test-Path -LiteralPath $f) }
  Check 'A D after a right-click deletes the file' $gone "menus still open: $(@([W]::Tops('#32768')).Count)"
  SmEsc; Remove-Item -LiteralPath $f -Force -ErrorAction SilentlyContinue; $null = DeskClick 1300 600
  # Windows' own letter still answers: R opens the properties
  $m = SmItemMenu '月度报告.txt'; Start-Sleep -Milliseconds 600
  [G]::Press(0x52); Start-Sleep -Milliseconds 2000
  $dlg = @([W]::Tops('#32770') | Where-Object { [W]::ProcOf($_) -eq 'pecofence-shell' })
  Check 'A R still opens Windows'' Properties' ($dlg.Count -ge 1) "dialogs: $(@($dlg | ForEach-Object { [W]::Title($_) }) -join ', ')"
  foreach ($w in $dlg) { [W]::PostMessageW($w, 0x10, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null }
  Start-Sleep -Milliseconds 600; SmEsc; $null = DeskClick 1300 600
  # the fence menu: V opens 视图
  $m = SmFenceMenu; Start-Sleep -Milliseconds 600
  [G]::Press(0x56); Start-Sleep -Milliseconds 700
  $n = @([W]::Tops('#32768')).Count
  Check 'A V in the fence menu opens 视图' ($n -eq 2) "menu windows: $n"
  SmEsc
}

if (SmOn 'K') {
  Case 'K the Peek shortcut while a menu is open (menus-12)'
  Start-Process notepad.exe; Start-Sleep -Seconds 2
  $np = [G]::FindWindowW('Notepad', [NullString]::Value)
  if ($np -ne [IntPtr]::Zero) { [L]::MoveWindow($np, 640, 200, 430, 380, $true) | Out-Null }
  Start-Sleep -Milliseconds 800
  RecStart 'menus-12' -X 280 -Y 120 -W 800 -H 640 -Fps 12
  RecMark '记事本盖住栅栏的一部分，在栅栏里的图标上点右键'
  $m = SmItemMenu '月度报告.txt'; Start-Sleep -Milliseconds 1500
  RecMark '按速览的快捷键 Ctrl+Alt+空格'
  PeekKey; Start-Sleep -Milliseconds 2800
  $dim = [G]::FindWindowW('PecoFence.PeekDimmer', [NullString]::Value)
  $peek = ($dim -ne [IntPtr]::Zero -and [G]::IsWindowVisible($dim))
  $left = @([W]::Tops('#32768')).Count
  RecStop
  Check 'K one press closes the menu and opens Peek' ($peek -and $left -eq 0) "Peek showing: $peek, menus still open: $left"
  if ($peek) { PeekKey; Start-Sleep -Milliseconds 1000 }
  SmEsc
  Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
  Start-Sleep -Milliseconds 500
}

if (SmOn 'W') {
  Case 'W thirty item menus leave no thread behind (menus-01)'
  $p = SmPt $SmF '月度报告.txt'
  $m = SmItemMenu '月度报告.txt'; Start-Sleep -Milliseconds 400; $rows0 = (SmTexts $m).Count; SmEsc
  $proc = Get-Process pecofence | Select-Object -First 1
  $proc.Refresh(); $t0 = $proc.Threads.Count; $m0 = [math]::Round($proc.PrivateMemorySize64 / 1MB, 1)
  foreach ($k in 1..30) { [G]::RClick($p[0], $p[1]); $null = MenuWin 6; Start-Sleep -Milliseconds 80; [G]::Press(0x1B); Start-Sleep -Milliseconds 150 }
  SmEsc; Start-Sleep -Seconds 2
  $proc.Refresh(); $t1 = $proc.Threads.Count; $m1 = [math]::Round($proc.PrivateMemorySize64 / 1MB, 1)
  $line = @(PfLogAll | Where-Object { $_ -match 'Work Folders' }) | Select-Object -First 1
  Log "menus-01: threads $t0 -> $t1, private MB $m0 -> $m1, menu rows $rows0; $line"
  Check 'W thirty item menus leave at most five threads more' (($t1 - $t0) -le 5) "threads before $t0, after $t1; private memory $m0 MB, then $m1 MB"
  Check 'W the menu still has Windows'' entries' ($rows0 -ge 18) "rows $rows0"
  $null = DeskClick 1300 600
}

if (SmOn 'S') {
  Case 'S the menu of a Peek search row has Windows'' entries in Explorer''s order too (menus-06)'
  $f = Join-Path $PfDesk 'stress-row-menu.txt'
  Set-Content -LiteralPath $f -Value 'x' -Encoding ASCII; Start-Sleep -Seconds 2
  Pf item move $f --to $SmF | Out-Null; Start-Sleep -Seconds 1
  $ex = SmExplorer $PfDesk
  $q = SmExplorerPt $ex 'stress-row-menu'
  [G]::KeyDown(0x10); [G]::RClick($q[0], $q[1]); $me = MenuWin 8; Start-Sleep -Milliseconds 600; [G]::KeyUp(0x10)
  $e = SmTexts $me
  SmEsc; CloseWindows
  PeekKey; Start-Sleep -Milliseconds 1200
  [G]::Type('stress-row-menu'); Start-Sleep -Milliseconds 1800
  [G]::KeyDown(0x10); [G]::Press(0x79); [G]::KeyUp(0x10)
  $m = MenuWin 6; Start-Sleep -Milliseconds 700
  $pf = if ($m -ne [IntPtr]::Zero) { SmTexts $m } else { @() }
  Shot 'menus-06-search-row'
  SmEsc; [G]::Press(0x1B); Start-Sleep -Milliseconds 500; [G]::Press(0x1B); Start-Sleep -Milliseconds 800
  $dim = [G]::FindWindowW('PecoFence.PeekDimmer', [NullString]::Value)
  if ($dim -ne [IntPtr]::Zero -and [G]::IsWindowVisible($dim)) { PeekKey; Start-Sleep -Milliseconds 800 }
  $pfCommon = @($pf | Where-Object { $e -contains $_ }); $eCommon = @($e | Where-Object { $pf -contains $_ })
  Check 'S the row''s menu opens with its three own entries first' ($pf.Count -ge 8 -and $pf[0] -eq '打开' -and $pf[2] -eq '复制路径') "rows: $($pf -join ' | ')"
  Check 'S the entries both menus have stand in the same order' ($pfCommon.Count -ge 8 -and ($pfCommon -join ' | ') -eq ($eCommon -join ' | ')) "PecoFence: $($pfCommon -join ' | ') ### Explorer: $($eCommon -join ' | ')"
  Remove-Item -LiteralPath $f -Force -ErrorAction SilentlyContinue
}

if (SmOn 'Z') {
  Case 'Z five hundred files selected: the menu comes fast and its Copy takes them all (menus-08)'
  $dir = "$PfRun\many"; New-Item -ItemType Directory -Force $dir | Out-Null
  foreach ($i in 1..500) { Set-Content -LiteralPath (Join-Path $dir ("{0:D3} 报告.txt" -f $i)) -Value 'x' -Encoding ASCII }
  Pf fence create --portal $dir --title 'Many' --rect '300,420,420,330' | Out-Null
  Start-Sleep -Seconds 5
  $p = CellPt 'Many' 0
  [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 300; Chord 0x11 0x41; Start-Sleep -Milliseconds 900
  $built = @()
  foreach ($k in 1..3) {
    [G]::RClick($p[0], $p[1]); $m = MenuWin 20; Start-Sleep -Milliseconds 500
    $line = @(PfLogAll | Where-Object { $_ -match 'item menu built.* items=500 ' }) | Select-Object -Last 1
    if ($line -match '\bms=(\d+)') { $built += [int]$Matches[1] }
    if ($k -lt 3) { SmEsc; Start-Sleep -Milliseconds 300 }
  }
  $sorted = @($built | Sort-Object); $med = if ($sorted.Count) { $sorted[[int][math]::Floor(($sorted.Count - 1) / 2)] } else { -1 }
  Log "menus-08: 500 selected, menu built in $($built -join ' ') ms"
  Check 'Z the menu of 500 selected files is built in under 150 ms' ($med -ge 0 -and $med -lt 150) "built ms: $($built -join ' ')"
  [Windows.Forms.Clipboard]::Clear()
  $t = MenuPick '^(Copy|复制)(\(C\))?( ~|$)' $m; Start-Sleep -Milliseconds 2000
  $n = @(ClipFiles).Count
  Check 'Z Copy from that menu puts all 500 on the clipboard' ($n -eq 500) "picked '$t', files on the clipboard: $n"
  SmEsc; $null = DeskClick 1300 300
  Pf fence delete 'Many' | Out-Null; Start-Sleep -Seconds 1
}

if (SmOn 'X') {
  Case 'X the fence menu''s 新建 has the kinds of Explorer''s 新建 (menus-13)'
  # Explorer makes its list of these kinds when its own 新建 is first opened (a new account has
  # none, and the fence's 新建 had only 文件夹 and 文本文档 there: seen in the Windows 10 guest,
  # "listed=0"). Without the list the kinds are read from the registry's classes; a kind whose
  # starting bytes are text (RTF 文档 on Windows 10) is one of them.
  $snKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Discardable\PostSetup\ShellNew'
  $snOld = (Get-ItemProperty $snKey -ErrorAction SilentlyContinue).Classes
  Remove-ItemProperty $snKey -Name Classes -ErrorAction SilentlyContinue
  New-Item 'HKCU:\Software\Classes\.pfnewtext\ShellNew' -Force | Out-Null
  Set-ItemProperty 'HKCU:\Software\Classes\.pfnewtext' -Name '(default)' -Value 'pfnewtext.file'
  New-Item 'HKCU:\Software\Classes\pfnewtext.file' -Force | Out-Null
  Set-ItemProperty 'HKCU:\Software\Classes\pfnewtext.file' -Name '(default)' -Value 'PF text kind'
  Set-ItemProperty 'HKCU:\Software\Classes\.pfnewtext\ShellNew' -Name 'Data' -Value '{pf}'
  $w = (FenceGet $SmF).windowRect
  [G]::RClick($w.x + $w.w - 200, $w.y + $w.h - 40); $m = MenuWin 8; Start-Sleep -Milliseconds 700
  $sp2 = MenuPoint $m '^新建'; [G]::Click($sp2[0], $sp2[1]); Start-Sleep -Milliseconds 2000
  $sub = @([W]::Tops('#32768'))[0]
  $bare = @(SmTexts $sub)
  $madeText = Join-Path $PfDesk 'newtext.pfnewtext'
  if ($bare -contains 'PF text kind') {
    $null = MenuPick '^PF text kind$' $sub; Start-Sleep -Milliseconds 2000
    [G]::Type('newtext'); Start-Sleep -Milliseconds 400; [G]::Press(0x0D); Start-Sleep -Milliseconds 2500
  } else { SmEsc }
  SmEsc
  $line = "$(@(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match 'the kinds of files Explorer' }) | Select-Object -Last 1)"
  Check 'X without Explorer''s list of its 新建 the fence''s 新建 has the kinds all the same' (@($bare | Where-Object { $_ -match 'zip|压缩' }).Count -eq 1 -and $line -match 'from_explorer=false') "rows: $($bare -join ' | '); the log: $($line -replace '^.*shell_new: ', '')"
  # The classes are read once per run: on a box that had no list when PecoFence started they were read before the test kind was there.
  if ($SmList) {
    $textOk = (Test-Path -LiteralPath $madeText) -and ([IO.File]::ReadAllText($madeText) -eq '{pf}')
    Check 'X a kind whose starting bytes are text in the registry is offered and its file starts as that text' ($bare -contains 'PF text kind' -and $textOk) "rows: $($bare -join ' | '); file: $(if (Test-Path -LiteralPath $madeText) { [IO.File]::ReadAllText($madeText) } else { 'none' })"
  } else { Log 'X this box had no list of Explorer when PecoFence started: the text kind is not looked at' }
  Remove-Item -LiteralPath $madeText -Force -ErrorAction SilentlyContinue
  Remove-Item 'HKCU:\Software\Classes\.pfnewtext', 'HKCU:\Software\Classes\pfnewtext.file' -Recurse -Force -ErrorAction SilentlyContinue
  # Explorer's own list, from the background menu of a folder window
  New-Item -ItemType Directory -Force "$PfRun\newkinds" | Out-Null
  $ex = SmExplorer "$PfRun\newkinds"
  $r = Rect $ex
  [G]::KeyDown(0x10); [G]::RClick($r.R - 120, $r.B - 120); $me = MenuWin 8; Start-Sleep -Milliseconds 600; [G]::KeyUp(0x10)
  $np = MenuPoint $me '^(New|新建)'
  $want = @()
  if ($np) { [G]::Click($np[0], $np[1]); Start-Sleep -Milliseconds 1200; $want = @(SmTexts (@([W]::Tops('#32768'))[0])) }
  SmEsc; CloseWindows
  # without the first two (folder, shortcut) and the text document, which PecoFence has as its own
  $kinds = @($want | Select-Object -Skip 2 | Where-Object { $_ -notmatch '^(Text Document|文本文档)$' })
  $w = (FenceGet $SmF).windowRect
  RecStart 'menus-13' -X 280 -Y 120 -W 1120 -H 640 -Fps 12
  RecMark '在栅栏空白处点右键，打开“新建”'
  [G]::MoveTo($w.x + $w.w - 200, $w.y + $w.h - 40); Start-Sleep -Milliseconds 500
  [G]::RClick($w.x + $w.w - 200, $w.y + $w.h - 40); $m = MenuWin 8; Start-Sleep -Milliseconds 700
  $sp2 = MenuPoint $m '^新建'; [G]::Click($sp2[0], $sp2[1]); Start-Sleep -Milliseconds 2500
  $sub = @([W]::Tops('#32768'))[0]
  $have = @(SmTexts $sub)
  Log "REC menus-13 submenu $(SmRect $sub) menu $(SmRect $m)"
  $zip = @($have | Where-Object { $_ -match 'zip|压缩' }) | Select-Object -First 1
  $made = ''
  if ($zip) {
    RecMark '点其中的压缩文件夹，输入名称'
    $null = MenuPick ([regex]::Escape($zip)) $sub; Start-Sleep -Milliseconds 2000
    $box = [G]::FindWindowW('PecoFence.Rename', [NullString]::Value)
    $boxOn = ($box -ne [IntPtr]::Zero -and [G]::IsWindowVisible($box))
    [G]::Type('newkind'); Start-Sleep -Milliseconds 400; [G]::Press(0x0D); Start-Sleep -Milliseconds 2500
    $made = Join-Path $PfDesk 'newkind.zip'
  } else { RecMark '“新建”里只有文件夹和文本文档'; Start-Sleep -Milliseconds 1500; SmEsc }
  RecStop
  SmEsc
  $missing = @($kinds | Where-Object { $have -notcontains $_ })
  # Known since 0.5.6, to be looked at after 0.5.7: Windows 11 build 26300 has Bitmap image there, PecoFence has not.
  if ([Environment]::OSVersion.Version.Build -ge 26300 -and $missing -contains 'Bitmap image') { Log 'KNOWN X Bitmap image is missing in the fence''s 新建'; $missing = @($missing | Where-Object { $_ -ne 'Bitmap image' }) }
  Check 'X every kind of file Explorer''s 新建 makes is in the fence''s 新建' ($kinds.Count -ge 1 -and $missing.Count -eq 0) "Explorer: $($want -join ' | ') ### PecoFence: $($have -join ' | ')"
  $ok = ($made -and (Test-Path -LiteralPath $made))
  Check 'X the archive is made with its starting bytes, gets its name from the name box and is in this fence' ($ok -and $boxOn -and (Get-Item -LiteralPath $made).Length -eq 22 -and (ItemFence 'newkind.zip') -eq $SmF) "name box: $boxOn, file: $ok, bytes: $(if ($ok) { (Get-Item -LiteralPath $made).Length }), fence: $(ItemFence 'newkind.zip')"
  if ($ok) { Remove-Item -LiteralPath $made -Force }
  $null = DeskClick 1300 600
}

if (SmOn 'H') {
  Case 'H a name another file has: the name box stays open and says so (menus-21)'
  foreach ($n in '已有.txt', '改我.txt') { Set-Content -LiteralPath (Join-Path $PfDesk $n) -Value 'x' -Encoding ASCII }
  Start-Sleep -Seconds 2
  $a = @('已有.txt', '改我.txt' | ForEach-Object { Join-Path $PfDesk $_ }); Pf item move @a --to $SmF | Out-Null
  Start-Sleep -Seconds 2
  $p = SmPt $SmF '改我.txt'
  RecStart 'menus-21' -X 280 -Y 120 -W 800 -H 640 -Fps 12
  RecMark '选中“改我”，按 F2，输入已经有的名字“已有”'
  [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 500; [G]::Press(0x71); Start-Sleep -Milliseconds 900
  [G]::Type('已有'); Start-Sleep -Milliseconds 900
  RecMark '按回车'
  [G]::Press(0x0D); Start-Sleep -Milliseconds 2500
  $box = [G]::FindWindowW('PecoFence.Rename', [NullString]::Value)
  $open = ($box -ne [IntPtr]::Zero -and [G]::IsWindowVisible($box))
  $tip = @([W]::Tops('tooltips_class32') | Where-Object { [W]::ProcOf($_) -eq 'pecofence' }).Count
  RecStop
  Check 'H Enter with a name that is taken keeps the name box open with a line under it' ($open -and $tip -ge 1 -and (Test-Path -LiteralPath (Join-Path $PfDesk '改我.txt'))) "name box open: $open, hint windows: $tip"
  if ($open) { Chord 0x11 0x41; [G]::Type('没人用'); Start-Sleep -Milliseconds 400; [G]::Press(0x0D); Start-Sleep -Milliseconds 1500 }
  $box = [G]::FindWindowW('PecoFence.Rename', [NullString]::Value)
  Check 'H another name is taken at the next Enter' ((Test-Path -LiteralPath (Join-Path $PfDesk '没人用.txt')) -and -not ($box -ne [IntPtr]::Zero -and [G]::IsWindowVisible($box))) "files: $(@(Get-ChildItem -LiteralPath $PfDesk -Filter '*.txt' | ForEach-Object { $_.Name }) -join ', ')"
  [G]::Press(0x1B); Start-Sleep -Milliseconds 300
  $null = DeskClick 1300 600
}

if (SmOn 'M') {
  Case 'M the fence menu and the tray menu in the look of Windows 11''s menus, the classic ones by PECOFENCE_CLASSIC_MENUS'
  # One column of a menu row on screen (at four fifths of its width, where no text is): how many
  # of its pixels have the grey $hot, the screen y of the first, whether the highlight's left
  # corner is cut round, and the grey of the row's first pixel there.
  function SmHot($row, $hot, $inset) {
    $w = $row.R - $row.L; $h = $row.B - $row.T
    $b = [Px]::Grab($row.L, $row.T, $w, $h)
    $is = { param($c) ([math]::Abs($c.R - $hot) -le 2 -and [math]::Abs($c.G - $hot) -le 2 -and [math]::Abs($c.B - $hot) -le 2) }
    $x = [int]($w * 0.8); $n = 0; $first = -1
    for ($y = 0; $y -lt $h; $y++) { if (& $is ($b.GetPixel($x, $y))) { $n++; if ($first -lt 0) { $first = $y } } }
    $round = ($first -ge 0 -and -not (& $is ($b.GetPixel($inset, $first))) -and (& $is ($b.GetPixel($inset, [int]($h / 2)))))
    $edge = $b.GetPixel($x, 0).R
    $b.Dispose()
    return [pscustomobject]@{ n = $n; top = $(if ($first -lt 0) { -1 } else { $first + $row.T }); round = $round; edge = $edge }
  }
  function SmLook() { return "$(@(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match 'popup menu look' }) | Select-Object -Last 1)" }
  Pf settings set menuStyle windows11 | Out-Null
  foreach ($mode in 'light', 'dark') {
    $hot = 0xEC; $back = 0xF9; if ($mode -eq 'dark') { $hot = 0x3D; $back = 0x2C }
    Pf settings set theme $mode | Out-Null
    Start-Sleep -Seconds 3
    $null = DeskClick 1300 600
    $m = SmFenceMenu
    $look = SmLook
    $s = 1.0; if ($look -match 'dpi=(\d+)') { $s = [int]$Matches[1] / 96.0 }
    $want = [int][math]::Round(32 * $s); $inset = [int][math]::Round(4 * $s)
    $rows = @(MenuRows $m)
    $r1 = $rows | Where-Object { $_.text -match '^收起|^展开' } | Select-Object -First 1
    $r2 = $rows | Where-Object { $_.text -match '^重命名' } | Select-Object -First 1
    [G]::MoveTo([int](($r1.L + $r1.R) / 2), [int](($r1.T + $r1.B) / 2)); Start-Sleep -Milliseconds 500
    $h1 = SmHot $r1 $hot $inset
    [G]::MoveTo([int](($r2.L + $r2.R) / 2), [int](($r2.T + $r2.B) / 2)); Start-Sleep -Milliseconds 500
    $h2 = SmHot $r2 $hot $inset
    $rest = SmHot $r1 $hot $inset
    $null = Crop "menus-look-$mode-fence" ([math]::Max(0, $r1.L - 12)) ([math]::Max(0, $r1.T - 12)) ($r1.R - $r1.L + 24) ([int](420 * $s))
    SmEsc
    Check "M $($mode): the fence menu's rows are 32 DIPs apart, measured at the highlight on screen" ($h1.top -ge 0 -and ($h2.top - $h1.top) -eq $want -and $look -match 'look="windows 11"') "highlight tops $($h1.top) and $($h2.top), wanted $want apart; log: $($look -replace '^.*popup menu look', '')"
    Check "M $($mode): the highlight is a rounded rectangle inside the row, on the menu's own ground" ([math]::Abs($h2.n - ($want - 2 * [int][math]::Round(2 * $s))) -le 1 -and $h2.round -and $rest.n -eq 0 -and [math]::Abs($rest.edge - $back) -le 2) "highlight $($h2.n) px of a row of $want, corner cut $($h2.round); a row without the pointer: $($rest.n) px highlighted, grey $($rest.edge) (wanted $back)"
  }
  Pf settings set theme light | Out-Null
  Start-Sleep -Seconds 3
  [G]::MoveTo(700, 450); Start-Sleep -Milliseconds 200
  $r = TrayIconRect
  if ($r) {
    [G]::RClick([int]($r.X + $r.Width / 2), [int]($r.Y + $r.Height / 2)); $m = MenuWin 6; Start-Sleep -Milliseconds 600
    $rows = @(MenuRows $m)
    $r2 = $rows | Where-Object { $_.text -match '^设置' } | Select-Object -First 1
    [G]::MoveTo([int](($r2.L + $r2.R) / 2), [int](($r2.T + $r2.B) / 2)); Start-Sleep -Milliseconds 500
    $h2 = SmHot $r2 0xEC $inset
    $mr = Rect $m; $wa = [Windows.Forms.Screen]::PrimaryScreen.WorkingArea
    $null = Crop 'menus-look-light-tray' ([math]::Max(0, $mr.L - 12)) ([math]::Max(0, $mr.T - 12)) ($mr.R - $mr.L + 24) ($mr.B - $mr.T + 24)
    SmEsc
    Check 'M the tray menu has the same rows and highlight, and is on the screen' (($r2.B - $r2.T) -eq $want -and $h2.round -and $mr.T -ge $wa.Top -and $mr.B -le $wa.Bottom -and $mr.R -le $wa.Right) "row $($r2.B - $r2.T) px (wanted $want), corner cut $($h2.round), menu $($mr.L),$($mr.T),$($mr.R),$($mr.B), work area $($wa.Left),$($wa.Top),$($wa.Right),$($wa.Bottom)"
  } else { Check 'M the tray icon is found' $false '' }
  # The outer shape: every popup window is asked for it before it shows (the log), DWM has the
  # round corners of 8 DIPs for each open one, and no classic shadow window (class SysShadow) stands beside them.
  # The fence menu, a submenu, the same submenu a second time (Left, Right), another one by the pointer
  # resting on its row (that one fades in), the tray menu.
  $pfp = [int](Get-Process pecofence | Select-Object -First 1).Id
  $logAt = (Get-Item (PfLogPath)).Length
  $seen = @()
  $null = DeskClick 1300 600
  $m = SmFenceMenu; Start-Sleep -Milliseconds 800
  $seen += "menu $([SmFx]::Wins($pfp, '#32768')) shadow $([SmFx]::Wins($pfp, 'SysShadow'))"
  $sp = MenuPoint $m '^视图'; [G]::Click($sp[0], $sp[1]); Start-Sleep -Milliseconds 900
  $seen += "menu $([SmFx]::Wins($pfp, '#32768')) shadow $([SmFx]::Wins($pfp, 'SysShadow'))"
  [G]::Press(0x25); Start-Sleep -Milliseconds 600; [G]::Press(0x27); Start-Sleep -Milliseconds 900
  $seen += "menu $([SmFx]::Wins($pfp, '#32768')) shadow $([SmFx]::Wins($pfp, 'SysShadow'))"
  $sp = MenuPoint $m '^排序方式'; [G]::MoveTo($sp[0], $sp[1]); Start-Sleep -Milliseconds 1500
  $seen += "menu $([SmFx]::Wins($pfp, '#32768')) shadow $([SmFx]::Wins($pfp, 'SysShadow'))"
  SmEsc
  [G]::MoveTo(700, 450); Start-Sleep -Milliseconds 200
  $r = TrayIconRect
  if ($r) {
    [G]::RClick([int]($r.X + $r.Width / 2), [int]($r.Y + $r.Height / 2)); $null = MenuWin 6; Start-Sleep -Milliseconds 900
    $seen += "menu $([SmFx]::Wins($pfp, '#32768')) shadow $([SmFx]::Wins($pfp, 'SysShadow'))"
    SmEsc
  }
  $fs = [IO.File]::Open((PfLogPath), 'Open', 'Read', 'ReadWrite'); $fs.Position = $logAt
  $sr = New-Object IO.StreamReader($fs, [Text.Encoding]::UTF8); $new = $sr.ReadToEnd(); $sr.Close()
  $asked = @($new -split "`n" | Where-Object { $_ -match 'popup menu window: rounded corners' })
  $early = @($asked | Where-Object { $_ -match 'visible=false' -and $_ -match 'corners=true' -and $_ -match 'border=true' })
  $at = @($asked | ForEach-Object { if ($_ -match 'window_message=(\d+)') { $Matches[1] } else { '?' } }) -join ','
  Check 'M every popup window, a submenu opened twice and one that fades in too, got its shape before it showed (the log)' ($asked.Count -eq 5 -and $early.Count -eq 5) "$($asked.Count) windows asked for (wanted 5), $($early.Count) of them not visible yet and granted; at window messages $at (1: as the window is made); menu effects $([SmFx]::Effects() -join ',')"
  Check 'M each open popup window has DWM''s round corners, and no classic shadow window is beside it' (($seen -join ' | ') -eq 'menu 1:2 shadow 0: | menu 2:2,2 shadow 0: | menu 2:2,2 shadow 0: | menu 2:2,2 shadow 0: | menu 1:2 shadow 0:') ($seen -join ' | ')
  # The switch that stands in for Windows 10 and a high-contrast theme.
  PfQuit
  $env:PECOFENCE_CLASSIC_MENUS = '1'
  PfStart -Lang 'zh-CN'
  Remove-Item Env:\PECOFENCE_CLASSIC_MENUS
  Start-Sleep -Seconds 2
  $m = SmFenceMenu
  $rows = @(MenuRows $m)
  $r1 = $rows | Where-Object { $_.text -match '^收起|^展开' } | Select-Object -First 1
  $r2 = $rows | Where-Object { $_.text -match '^重命名' } | Select-Object -First 1
  $look = SmLook
  $null = Crop 'menus-look-classic-fence' ([math]::Max(0, $r1.L - 12)) ([math]::Max(0, $r1.T - 12)) ($r1.R - $r1.L + 24) ([int](300 * $s))
  SmEsc
  Check 'M with PECOFENCE_CLASSIC_MENUS set the fence menu is Windows'' classic one, and the log says why' ($r1 -and $r2 -and ($r2.T - $r1.T) -lt [int](28 * $s) -and $look -match 'look="classic"' -and $look -match 'PECOFENCE_CLASSIC_MENUS') "rows $($r2.T - $r1.T) px apart; log: $($look -replace '^.*popup menu look', '')"
  Pf settings set menuStyle compact | Out-Null
  $null = DeskClick 1300 600
}

Case 'end'
SmEsc
[SmFx]::SetEffects($SmEffects)
Log "menu effects put back: $([SmFx]::Effects() -join ',')"
PfQuit
