# GitHub #314: after 新建 the new item's name is in edit at once, as on a Windows desktop: Enter or a
# click elsewhere keeps the typed name, Esc the default one. Every way to make an item, in every
# place it lands (an English box: New > Text Document, Folder, Compressed (zipped) Folder):
#   F  the fence menu's 新建 in a plain fence (a text document, then Esc on a second one)
#   K  Ctrl+Shift+N in a plain fence
#   P  the fence menu's 新建 in a folder fence
#   D  the desktop's own menu (Windows', after a right-click on the empty desktop): a text
#      document, a folder and a zipped folder (a file that is not empty); they land in 「桌面」,
#      arranged like the desktop
#   L  the same with 「桌面」 as a plain fence
#   R  the desktop's own menu while a rule takes text documents into a fence; GitHub #404: a rule for
#      the name that is typed takes the folder the desktop's menu made, and leaves one made in a fence
#   G  the same with 「桌面」 arranged like the desktop without 自由摆放, and the typed name kept
#      by a click elsewhere
#   O  the desktop's own menu while a rule takes the file into a fence that is rolled up: it opens
#   V  the desktop menu's 粘贴 of a copied file: Windows opens no name box for it, nor does a fence
#   W  the wait for what the menu makes is for one thing: an empty file that another program puts
#      on the desktop within the 30 s gets no name box after the menu's own new item, after a
#      click on a fence, and after another program's window came to the front
#   H  GitHub #341: the desktop's own menu after a right-click where one of Windows' own (hidden)
#      icons stands, while another program's window is in front. Windows takes such a click
#      without bringing the desktop to the front, so on Windows 11 PecoFence did not see it: the
#      new folder went into the fence its rule names with no name box (0.5.6). A folder that a
#      rule files, a zipped folder that stays in 「桌面」 (it goes under the click), and a folder
#      after a first menu at that spot was closed with Esc
#   run.sh [--var Part=FKPDLRGOVWH] tests/gh314-new-rename.ps1
#   --var Classic=1   Windows 11 with its old desktop menu switched back on (a registry value and
#      a restart of Explorer, both undone at the end; the manual line new-rename-classic-menu)
#   --var Rec=before|after   records the desktop menu's 新建 > 文本文档 for the before / after clip
#   --var Explorer=1   what Windows does by itself (no PecoFence, its own icons): case D only
# What is seen goes to shots\gh314.tsv: where the item landed, whether Windows' own (unseen) name
# box was up, PecoFence's name box, and what a typed name did.
trap { PfTrap $_; continue }
if (-not $Part) { $Part = 'FKPDLRGOVWH' }
# Part H reads the places of Windows' own icons. (job.ps1 loads DeskIcons on an EC2 box only: in a
# Hyper-V guest part H ended with "Unable to find type [DeskIcons]".)
. C:\pf\kit\deskicons.ps1
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class Lv {
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern IntPtr FindWindowExW(IntPtr p, IntPtr a, string c, string t);
  [DllImport("user32.dll")] static extern IntPtr SendMessageTimeoutW(IntPtr h, uint m, IntPtr w, IntPtr l, uint f, uint t, out IntPtr r);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  // The edit box of the desktop's icon view while one of its names is in edit (LVM_GETEDITCONTROL).
  public static string Edit(IntPtr defView) {
    IntPtr lv = FindWindowExW(defView, IntPtr.Zero, "SysListView32", null); if (lv == IntPtr.Zero) return "no list";
    IntPtr r; SendMessageTimeoutW(lv, 0x1018, IntPtr.Zero, IntPtr.Zero, 2, 1000, out r);
    return r == IntPtr.Zero ? "none" : ("up" + (IsWindowVisible(r) ? "" : ", not on screen"));
  }
}
'@
$G = "$PfRun\gh314"; $Dir = "$G\folder"
New-Item -ItemType Directory -Force $G, $Dir | Out-Null
function Note($case, $what) { "$case" + [char]9 + $what | Add-Content "$PfShots\gh314.tsv" -Encoding UTF8; Log "GH314 $($case): $what" }
function Names($dir) { return @(Get-ChildItem -LiteralPath $dir -Force -ErrorAction SilentlyContinue | Where-Object { $_.Name -ne 'desktop.ini' } | ForEach-Object Name) }
# Clicks the item of an open menu of Windows by its name (Windows 11's menu, or the classic one).
function WinMenuClick($name) {
  $cond = New-Object Windows.Automation.PropertyCondition([Windows.Automation.AutomationElement]::NameProperty, $name)
  # Windows 10's classic desktop menu (#32768) hands its rows to UI Automation only after the
  # top-level windows were listed once (build 19045: 'New' was not found in 5 s without this).
  try { $null = [Windows.Automation.AutomationElement]::RootElement.FindAll([Windows.Automation.TreeScope]::Children, [Windows.Automation.Condition]::TrueCondition) } catch { }
  for ($i = 0; $i -lt 12; $i++) {
    foreach ($h in @([W]::Tops('Microsoft.UI.Content.PopupWindowSiteBridge')) + @([W]::Tops('XamlExplorerHostIslandWindow_WASDK')) + @([W]::Tops('#32768'))) {
      try { $e = [Windows.Automation.AutomationElement]::FromHandle($h).FindFirst([Windows.Automation.TreeScope]::Descendants, $cond) } catch { $e = $null }
      if ($e) { $r = $e.Current.BoundingRectangle; if ($r.Width -gt 0) { [G]::Click([int]($r.X + $r.Width / 2), [int]($r.Y + $r.Height / 2)); return $true } }
    }
    # Windows 11's old menu hands UI Automation no rows (build 26100): the classic menu's own rows.
    foreach ($h in @([W]::Tops('#32768'))) { $p = MenuPoint $h "^$([regex]::Escape($name))$"; if ($p) { [G]::Click($p[0], $p[1]); return $true } }
    Start-Sleep -Milliseconds 300
  }
  Log "menu item '$name' not found"
  return $false
}
# No key goes to Explorer's hidden progress window, which is in front after a Paste (lib.ps1).
function Esc314() { if (-not (ProgressFront)) { [G]::Press(0x1B) } }
function CloseDeskMenu() { for ($i = 0; $i -lt 3; $i++) { Esc314; Start-Sleep -Milliseconds 300 }; CloseMenus }
# The desktop's own menu at a bare spot, then the names given, one after the other.
function DeskMenu([string[]]$path) {
  $p = FreeSpot 700 620
  [G]::RClick($p[0], $p[1]); Start-Sleep -Milliseconds 1300
  $ok = $true
  foreach ($n in $path) { $ok = $ok -and (WinMenuClick $n); Start-Sleep -Milliseconds 900 }
  if (-not $ok) { CloseDeskMenu }
  return $ok
}
# A fence's own menu at its empty bottom left, then the rows given.
function FenceMenu($title, [string[]]$path) {
  $r = (FenceGet $title).windowRect
  [G]::RClick($r.x + 150, $r.y + $r.h - 40)
  $ok = $true
  foreach ($n in $path) { $m = MenuWin 5; if ($m -eq [IntPtr]::Zero) { $ok = $false; break }; Start-Sleep -Milliseconds 400; $ok = $ok -and [bool](MenuPick "^$([regex]::Escape($n))$" $m); Start-Sleep -Milliseconds 600 }
  if (-not $ok) { Log "fence menu of '$title': $(if ($m -ne [IntPtr]::Zero) { MenuTexts $m })"; CloseMenus }
  return $ok
}
function BoxUp([int]$ms = 3000) {
  $sw = [Diagnostics.Stopwatch]::StartNew()
  while ($sw.ElapsedMilliseconds -lt $ms) { if (@([W]::Tops('PecoFence.Rename')).Count) { return [int]$sw.ElapsedMilliseconds }; Start-Sleep -Milliseconds 50 }
  return -1
}
# One item made by $make in $dir: where it landed, the name boxes, and what a typed name does
# ($key: 0x0D Enter keeps the typed name, 0x1B Esc the default one, 1 a click on the bare desktop
# keeps the typed name too).
function One($case, $dir, [scriptblock]$make, $typed, [int]$key = 0x0D, [bool]$wantBox = $true, $wantWhere = '') {
  $before = Names $dir
  $made = & $make
  $box = BoxUp 3000
  $new = @()
  for ($i = 0; $i -lt 24 -and -not $new.Count; $i++) { $new = @(Names $dir | Where-Object { $before -notcontains $_ }); if (-not $new.Count) { Start-Sleep -Milliseconds 250 } }
  if (-not $made -or -not $new.Count) { Check "$($case): the item was made" $false "menu taken: $made; new in the folder: $($new -join ', ')"; CloseDeskMenu; return }
  $leaf = $new[0]; $ext = [IO.Path]::GetExtension($leaf)
  if ($box -lt 0) { $box = BoxUp 1500 }
  $where = if (Get-Process pecofence -ErrorAction SilentlyContinue) { ItemFence $leaf } else { 'Windows desktop' }
  $winEdit = [Lv]::Edit([W]::DefView())
  $front = [W]::Cls([L]::GetForegroundWindow())
  Shot ("gh314-" + ($case -replace '[^A-Za-z0-9]+', '-'))
  # The name is typed whether a box shows or not, as a person who knows Windows would.
  if (-not (ProgressFront)) { [G]::Type($typed) }; Start-Sleep -Milliseconds 300
  if ($key -eq 1) { $c = FreeSpot 500 760; [G]::Click($c[0], $c[1]) }
  elseif ($key -eq 0x1B) { Esc314 } else { [G]::Press($key) }
  Start-Sleep -Milliseconds 1500
  $after = @(Names $dir | Where-Object { $before -notcontains $_ })
  $wantName = if ($key -ne 0x1B) { "$typed$ext" } else { $leaf }
  $named = $after -contains $wantName
  $left = @([W]::Tops('PecoFence.Rename')).Count
  # After Enter the item is the selected one, as on a Windows desktop: Ctrl+C copies it.
  $sel = ''
  if ($key -eq 0x0D -and $box -ge 0) {
    [Windows.Forms.Clipboard]::Clear(); Start-Sleep -Milliseconds 150
    Chord 0x11 0x43; Start-Sleep -Milliseconds 500
    $sel = (@([Windows.Forms.Clipboard]::GetFileDropList()) | ForEach-Object { [IO.Path]::GetFileName($_) }) -join ','
    [Windows.Forms.Clipboard]::Clear()
  }
  Note $case "made '$leaf', landed in '$where'; PecoFence's name box: $(if ($box -ge 0) { "up after $box ms" } else { 'none' }); Windows' own name box of its icon view: $winEdit; in front: $front; after '$typed' and $(if ($key -eq 0x0D) { 'Enter' } elseif ($key -eq 1) { 'a click on the desktop' } else { 'Esc' }) the item is named '$($after -join ', ')'; name boxes left: $left; selected after Enter (Ctrl+C): '$sel'"
  if ($wantBox) {
    Check "$($case): the new item's name is in edit at once" ($box -ge 0) "name box: $(if ($box -ge 0) { "up after $box ms" } else { 'none within 4.5 s' }); landed in '$where'"
    Check "$($case): $(if ($key -eq 0x0D) { 'Enter keeps the typed name, and the item is the selected one' } elseif ($key -eq 1) { 'a click elsewhere keeps the typed name' } else { 'Esc keeps the default name' })" ($named -and $left -eq 0 -and ($key -ne 0x0D -or $sel -eq $wantName)) "now '$($after -join ', ')', wanted '$wantName'; name boxes left: $left$(if ($key -eq 0x0D) { "; Ctrl+C copied '$sel'" })"
  } else {
    Check "$($case): no name box opens" ($box -lt 0) "name box: $box ms; landed in '$where'"
  }
  if ($wantWhere) { $now = ItemFence $wantName; Check "$($case): it stands in '$wantWhere' under its name" ($now -eq $wantWhere) "'$wantName' is in '$now'" }
  CloseDeskMenu
  foreach ($n in $after) { Remove-Item -LiteralPath (Join-Path $dir $n) -Recurse -Force -ErrorAction SilentlyContinue }
  Start-Sleep -Milliseconds 1500
}

Case 'setup'
CloseWindows
$ClassicKey = 'HKCU\Software\Classes\CLSID\{86ca1aa0-34aa-4e8b-a509-50c905bae2a2}'
function RestartExplorer() {
  Stop-Process -Name explorer -Force; Start-Sleep -Seconds 6
  if (-not (Get-Process explorer -ErrorAction SilentlyContinue)) { Start-Process explorer.exe; Start-Sleep -Seconds 5 }
}
if ($Classic) {
  & reg.exe add "$ClassicKey\InprocServer32" /ve /d '' /f | Out-Null
  RestartExplorer
  Log "Windows 11's old desktop menu is switched on; taskbar window: $([G]::FindWindowW('Shell_TrayWnd', [NullString]::Value))"
}
Get-ChildItem -LiteralPath $PfDesk -Force | Where-Object { $_.Name -like 'New *' -or $_.Name -like 'gh314*' } | Remove-Item -Recurse -Force -ErrorAction SilentlyContinue
if ($Explorer) {
  # Windows by itself: its own icons show, no PecoFence.
  One 'X Windows itself, the desktop menu: a text document' $PfDesk { DeskMenu @('New', 'Text Document') } 'gh314 win'
  One 'X Windows itself, the desktop menu: a folder' $PfDesk { DeskMenu @('New', 'Folder') } 'gh314 winf'
} else {
  PfStart
  Pf settings set featureTips false | Out-Null
  ClearFences | Out-Null
  foreach ($r in @(Rules)) { if ($r -and $r.id) { Pf rule remove "$($r.id)" | Out-Null } }
  Pf fence create --title Alpha --rect '1000,60,520,300' | Out-Null
  Pf fence create --portal $Dir --rect '1000,420,520,300' | Out-Null
  Start-Sleep -Seconds 3
  $null = PfWaitLog 'shell menu prewarmed|shell menu prewarm failed|shell menu not prewarmed' 60
  $inbox = FenceGet inbox
  Check 'setup: the fences are there, 「桌面」 is arranged like the desktop' ([bool](FenceGet Alpha).windowRect -and [bool](FenceGet folder).windowRect -and $inbox.desktopLayout) "desktopLayout=$($inbox.desktopLayout); fences: $((@(PfJson fence list) | ForEach-Object { $_.title }) -join ', ')"

  if ($Part -match 'F') {
    Case 'F: the fence menu''s 新建 in a plain fence'
    One 'F a plain fence, its menu: a text document' $PfDesk { FenceMenu Alpha @('New', 'Text Document') } 'gh314 f'
    One 'F a plain fence, its menu: a text document, Esc' $PfDesk { FenceMenu Alpha @('New', 'Text Document') } 'gh314 fe' 0x1B
  }
  if ($Part -match 'K') {
    Case 'K: Ctrl+Shift+N in a plain fence'
    One 'K a plain fence, Ctrl+Shift+N' $PfDesk { $r = (FenceGet Alpha).windowRect; [G]::Click($r.x + 150, $r.y + $r.h - 40); Start-Sleep -Milliseconds 500; [G]::KeyDown(0x11); [G]::KeyDown(0x10); [G]::Press(0x4E); [G]::KeyUp(0x10); [G]::KeyUp(0x11); $true } 'gh314 k'
  }
  if ($Part -match 'P') {
    Case 'P: the fence menu''s 新建 in a folder fence'
    One 'P a folder fence, its menu: a text document' $Dir { FenceMenu folder @('New', 'Text Document') } 'gh314 p'
  }
  if ($Part -match 'D') {
    Case 'D: the desktop''s own menu, 「桌面」 arranged like the desktop'
    One 'D the desktop menu: a text document' $PfDesk { DeskMenu @('New', 'Text Document') } 'gh314 d'
    One 'D the desktop menu: a folder' $PfDesk { DeskMenu @('New', 'Folder') } 'gh314 df'
    One 'D the desktop menu: a zipped folder (not empty)' $PfDesk { DeskMenu @('New', 'Compressed (zipped) Folder') } 'gh314 dz'
    One 'D the desktop menu: a text document, Esc' $PfDesk { DeskMenu @('New', 'Text Document') } 'gh314 de' 0x1B
  }
  if ($Part -match 'L') {
    Case 'L: the desktop''s own menu, 「桌面」 a plain fence'
    Pf fence set inbox desktopLayout false | Out-Null; Start-Sleep -Seconds 2
    One 'L the desktop menu, 「桌面」 plain: a text document' $PfDesk { DeskMenu @('New', 'Text Document') } 'gh314 l'
    Pf fence set inbox desktopLayout true | Out-Null; Start-Sleep -Seconds 2
  }
  if ($Part -match 'R') {
    Case 'R: the desktop''s own menu while a rule takes text documents into a fence'
    Pf rule add --name 'gh314 txt' --ext txt --to Alpha --index 0 | Out-Null; Start-Sleep -Seconds 1
    One 'R the desktop menu, a rule takes the file into Alpha' $PfDesk { DeskMenu @('New', 'Text Document') } 'gh314 r'
    Pf rule add --name 'gh314 txt name' --name-contains gh404desk --to Alpha --index 0 | Out-Null
    Pf rule add --name 'gh314 txt fence' --name-contains gh404fence --to inbox --index 0 | Out-Null; Start-Sleep -Seconds 1
    One 'R the desktop menu, a rule asks for the typed name: a folder' $PfDesk { DeskMenu @('New', 'Folder') } 'gh404desk' 0x0D $true 'Alpha'
    One 'R Alpha''s menu, a rule for 「桌面」 asks for the typed name: a folder' $PfDesk { FenceMenu Alpha @('New', 'Folder') } 'gh404fence' 0x0D $true 'Alpha'
    foreach ($r in @(Rules)) { if ($r -and $r.name -like 'gh314 txt*') { Pf rule remove "$($r.id)" | Out-Null } }
  }
  if ($Part -match 'G') {
    Case 'G: the desktop''s own menu, 「桌面」 arranged like the desktop without 自由摆放'
    Pf fence set inbox freePlacement false | Out-Null; Start-Sleep -Seconds 2
    One 'G the desktop menu, 「桌面」 without 自由摆放: a folder' $PfDesk { DeskMenu @('New', 'Folder') } 'gh314 g'
    Pf fence set inbox freePlacement true | Out-Null; Start-Sleep -Seconds 2
    One 'G the desktop menu: a folder, the name kept by a click elsewhere' $PfDesk { DeskMenu @('New', 'Folder') } 'gh314 gc' 1
  }
  if ($Part -match 'O') {
    Case 'O: the desktop''s own menu while a rule takes the file into a rolled fence'
    Pf rule add --name 'gh314 txt' --ext txt --to Alpha --index 0 | Out-Null; Start-Sleep -Seconds 1
    Pf fence roll Alpha | Out-Null; Start-Sleep -Seconds 1
    $rolled = (FenceGet Alpha).rolledUp
    One 'O the desktop menu, a rule takes the file into rolled Alpha' $PfDesk { DeskMenu @('New', 'Text Document') } 'gh314 o'
    Check 'O the rolled fence was rolled up before and is open for the new item' ($rolled -and -not (FenceGet Alpha).rolledUp) "rolled before: $rolled; now: $((FenceGet Alpha).rolledUp)"
    foreach ($r in @(Rules)) { if ($r -and $r.name -eq 'gh314 txt') { Pf rule remove "$($r.id)" | Out-Null } }
  }
  if ($Part -match 'H') {
    Case 'H: the right-click is where one of Windows'' own (hidden) icons stands, another program in front'
    Pf rule add --name 'gh341 txt' --ext txt --to Alpha --index 0 | Out-Null
    Pf rule add --name 'gh341 folders' --type folders --to Alpha --index 0 | Out-Null
    1..6 | ForEach-Object { Set-Content -LiteralPath (Join-Path $PfDesk ("gh314 doc {0:d2}.txt" -f $_)) -Value 'x' }
    Start-Sleep -Seconds 4
    # Windows' own desktop has an icon for each of them, at a place of its own; the files stand
    # in Alpha, so that place is bare desktop for PecoFence. The lowest one of Windows' column.
    [DeskIcons]::ResumeNotices(8); [DeskIcons]::Refresh(); Start-Sleep -Seconds 3
    $spot = @([DeskIcons]::List()) | ForEach-Object { $f = $_ -split '\|'; [pscustomobject]@{ name = $f[3]; x = [int]$f[1]; y = [int]$f[2] } } | Where-Object { $_.name -like 'gh314 doc*' } | Sort-Object y -Descending | Select-Object -First 1
    $hx = $spot.x + 36; $hy = $spot.y + 30
    Start-Process notepad.exe
    for ($i = 0; $i -lt 60 -and -not (@([W]::Tops('Notepad')).Count); $i++) { Start-Sleep -Milliseconds 250 }
    $nw = @([W]::Tops('Notepad'))[0]
    [void][L]::MoveWindow($nw, 300, 300, 420, 300, $true)
    Check 'H setup: the files stand in Alpha, and Windows has a hidden icon of one of them on bare desktop' ($spot -and (ItemFence "$($spot.name).txt") -eq 'Alpha' -and [W]::RootClassAt($hx, $hy) -notmatch 'PecoFence|Notepad') "Windows has '$($spot.name)' at $($spot.x),$($spot.y); PecoFence has it in '$(ItemFence "$($spot.name).txt")'; at $hx,$hy stands: $([W]::RootClassAt($hx, $hy))"
    # The other program's window is in front; then the right-click at that place, and the rows.
    function HiddenSpotMenu([string[]]$path, [bool]$escFirst = $false) {
      [void][G]::SetForegroundWindow($nw); Start-Sleep -Milliseconds 800
      if ($escFirst) { [G]::RClick($hx, $hy); Start-Sleep -Milliseconds 1300; CloseDeskMenu; Start-Sleep -Milliseconds 500 }
      Log "H in front before the right-click at $hx,$($hy): $([W]::Cls([L]::GetForegroundWindow()))"
      $said = { @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match 'desktop menu opened there' }).Count }
      $before = & $said
      [G]::RClick($hx, $hy); Start-Sleep -Milliseconds 1300
      $script:HNoticed = (& $said) - $before
      $ok = $true
      foreach ($n in $path) { $ok = $ok -and (WinMenuClick $n); Start-Sleep -Milliseconds 900 }
      if (-not $ok) { CloseDeskMenu }
      return $ok
    }
    One 'H another program in front, a hidden icon''s place: a folder that a rule files' $PfDesk { HiddenSpotMenu @('New', 'Folder') } 'gh341 h' 0x0D $true 'Alpha'
    $placed = @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match "new icons placed at the desktop menu's click" }).Count
    One 'H another program in front, a hidden icon''s place: a zipped folder, which stays in 「桌面」' $PfDesk { HiddenSpotMenu @('New', 'Compressed (zipped) Folder') } 'gh341 hz'
    $placedNow = @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match "new icons placed at the desktop menu's click" }).Count
    Check 'H the zipped folder''s icon went under the click' ($placedNow -gt $placed) "log lines 'new icons placed at the desktop menu''s click': $placed before, $placedNow after"
    One 'H the same after a first menu there was closed with Esc: a folder' $PfDesk { HiddenSpotMenu @('New', 'Folder') $true } 'gh341 he' 0x0D $true 'Alpha'
    Check 'H that second right-click was noticed itself (the menu''s own window was in front, left there by the first)' ($HNoticed -ge 1) "log lines 'desktop menu opened there' with the second right-click: $HNoticed"
    Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    foreach ($r in @(Rules)) { if ($r -and $r.name -like 'gh341*') { Pf rule remove "$($r.id)" | Out-Null } }
  }
  if ($Rec) {
    # The before / after clip: 新建 > 文本文档 in the desktop's menu, then a name is typed.
    . C:\pf\kit\rec.ps1
    Case "R: recorded ($Rec)"
    $before = Names $PfDesk
    $p = FreeSpot 700 560
    [G]::MoveTo(560, 460); Start-Sleep -Milliseconds 500
    RecStart "N-$Rec" -X 300 -Y 260 -W 900 -H 560 -Fps 15
    Start-Sleep -Milliseconds 700
    RecMark '在桌面空白处右键，选「新建 › 文本文档」'
    Glide 560 460 $p[0] $p[1] 10 40; Start-Sleep -Milliseconds 300
    [G]::RClick($p[0], $p[1]); Start-Sleep -Milliseconds 1300
    $null = WinMenuClick 'New'; Start-Sleep -Milliseconds 1000
    $null = WinMenuClick 'Text Document'
    Start-Sleep -Milliseconds 2000
    RecMark '直接输入名字「会议记录」，按回车'
    [G]::Type('meeting notes'); Start-Sleep -Milliseconds 600; [G]::Press(0x0D)
    Start-Sleep -Milliseconds 2500
    RecMark '结果'
    Start-Sleep -Milliseconds 2500
    RecStop
    $new = @(Names $PfDesk | Where-Object { $before -notcontains $_ })
    Check "R recorded ($Rec)" $true "the new item is named '$($new -join ', ')'"
    CloseDeskMenu
    foreach ($n in $new) { Remove-Item -LiteralPath (Join-Path $PfDesk $n) -Force -ErrorAction SilentlyContinue }
  }
  if ($Part -match 'W') {
    Case 'W: the wait is for one thing, and ends with a fence or another program in front'
    # An empty file as another program writes one, a moment after $then: no name box.
    function Other($case, [scriptblock]$then) {
      $p = FreeSpot 700 620
      [G]::RClick($p[0], $p[1]); Start-Sleep -Milliseconds 1300
      & $then
      Start-Sleep -Milliseconds 600
      $leaf = "gh314 other $([guid]::NewGuid().ToString('N').Substring(0, 6)).txt"
      [IO.File]::WriteAllBytes((Join-Path $PfDesk $leaf), [byte[]]@())
      $box = BoxUp 3000
      $where = WaitItemFence $leaf '' 1
      Note $case "an empty file written to the desktop landed in '$(ItemFence $leaf)'; PecoFence's name box: $(if ($box -ge 0) { "up after $box ms" } else { 'none' }); in front: $([W]::Cls([L]::GetForegroundWindow()))"
      Check "$($case): no name box opens" ($box -lt 0) "name box: $box ms"
      if ($box -ge 0) { [G]::Press(0x1B); Start-Sleep -Milliseconds 400 }
      Remove-Item -LiteralPath (Join-Path $PfDesk $leaf) -Force -ErrorAction SilentlyContinue
      Start-Sleep -Milliseconds 1200
    }
    Other 'W after the menu''s own new item (its box closed with Esc)' {
      $before = Names $PfDesk
      $null = WinMenuClick 'New'; Start-Sleep -Milliseconds 900; $null = WinMenuClick 'Text Document'
      $null = BoxUp 3000; Start-Sleep -Milliseconds 500; [G]::Press(0x1B); Start-Sleep -Milliseconds 800
      $script:WMade = @(Names $PfDesk | Where-Object { $before -notcontains $_ })
    }
    foreach ($n in $script:WMade) { Remove-Item -LiteralPath (Join-Path $PfDesk $n) -Force -ErrorAction SilentlyContinue }
    Other 'W after the menu was left and a fence clicked' { CloseDeskMenu; $r = (FenceGet Alpha).windowRect; [G]::Click($r.x + 150, $r.y + $r.h - 40) }
    Other 'W after the menu was left and another program''s window came to the front' { CloseDeskMenu; Start-Process notepad.exe; for ($i = 0; $i -lt 60 -and -not (@([W]::Tops('Notepad')).Count); $i++) { Start-Sleep -Milliseconds 250 }; Start-Sleep -Milliseconds 800; Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process -Force; Start-Sleep -Milliseconds 800 }
  }
  if ($Part -match 'V') {
    Case 'V: the desktop menu''s 粘贴 of a copied file'
    Set-Content -LiteralPath "$G\gh314 pasted.txt" 'x'
    $list = New-Object Collections.Specialized.StringCollection; [void]$list.Add("$G\gh314 pasted.txt")
    [Windows.Forms.Clipboard]::SetFileDropList($list)
    One 'V the desktop menu: 粘贴' $PfDesk { DeskMenu @('Paste') } 'gh314 v' 0x1B $false
    [Windows.Forms.Clipboard]::Clear()
  }
}

Case 'cleanup'
CloseDeskMenu
if (PfAlive) { PfQuit }
Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
if ($Classic) {
  & reg.exe delete $ClassicKey /f | Out-Null
  RestartExplorer
  Log "Windows 11's own desktop menu is back"
}
Get-ChildItem -LiteralPath $PfDesk -Force | Where-Object { $_.Name -like 'New *' -or $_.Name -like 'gh314*' } | Remove-Item -Recurse -Force -ErrorAction SilentlyContinue
Remove-Item -Recurse -Force $G -ErrorAction SilentlyContinue
