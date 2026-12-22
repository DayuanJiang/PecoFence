# Windows' undo after 新建 in the desktop's own menu (crates/platform/src/shell_icons.rs, hand_over_show).
# What 新建 makes while PecoFence hides the desktop icons gets Explorer's name edit only when the
# icons show again. Explorer lost track of that edit (Windows' own fault: without PecoFence too,
# with its 「显示桌面图标」 off and on again): Ctrl+Z, Delete and F2 did nothing on the desktop from
# then on, and Ctrl+Z in a fence brought no deleted file back, until Explorer was started again.
# The name box ends by Esc, Enter, a click beside, a second 新建, a typed name; the icons come back
# by PecoFence's end, by 「临时显示 Windows 桌面」, by the setting 隐藏 Windows 桌面图标, by Windows' own menu
# and by the watchdog after PecoFence was ended from outside. After each: Delete and Ctrl+Z on the
# desktop, and in a fence of the next PecoFence. The icons keep their places, Windows' own and
# those of 「桌面」 with 自由摆放.
trap { PfTrap $_; continue }
Add-Type 'using System; using System.Runtime.InteropServices; public static class Un { [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr h, uint m, IntPtr w, IntPtr l); [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern IntPtr FindWindowExW(IntPtr p, IntPtr a, string c, string t); [DllImport("user32.dll")] static extern IntPtr GetShellWindow(); public static IntPtr List() { return FindWindowExW(FindWindowExW(GetShellWindow(), IntPtr.Zero, "SHELLDLL_DefView", null), IntPtr.Zero, "SysListView32", null); } }'
# Explorer started again, so that a fault of one case does not reach the next (start-before-shell.ps1
# has the reasons), and without the name of the test instance in its environment.
function UnExplorer() {
  [Un]::PostMessageW([G]::FindWindowW('Shell_TrayWnd', [NullString]::Value), 0x5B4, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null
  for ($k = 0; $k -lt 40 -and (Get-Process explorer -ErrorAction SilentlyContinue); $k++) { Start-Sleep -Milliseconds 250 }
  foreach ($p in @(Get-Process explorer -ErrorAction SilentlyContinue)) { & taskkill.exe /f /pid $p.Id 2>&1 | Out-Null }
  Start-Sleep -Seconds 1
  $name = $env:PECOFENCE_INSTANCE; Remove-Item Env:PECOFENCE_INSTANCE -ErrorAction SilentlyContinue
  Start-Process explorer.exe
  if ($name) { $env:PECOFENCE_INSTANCE = $name }
  for ($k = 0; $k -lt 60 -and [G]::FindWindowW('Progman', [NullString]::Value) -eq [IntPtr]::Zero; $k++) { Start-Sleep -Milliseconds 500 }
  Start-Sleep -Seconds 10
}
function UnMade() { return @(Get-ChildItem $PfDesk -Filter 'New *') }
function UnHas($n) { return (Test-Path -LiteralPath "$PfDesk\$n") }
function UnWait($n, $there, $sec = 6) { for ($k = 0; $k -lt $sec * 5 -and (UnHas $n) -ne $there; $k++) { Start-Sleep -Milliseconds 200 }; return ((UnHas $n) -eq $there) }
function UnNew() {
  $p = FreeSpot 780 480
  [G]::KeyDown(0x10); [G]::RClick($p[0], $p[1]); [G]::KeyUp(0x10)
  $h = MenuWin 6; Start-Sleep -Milliseconds 400
  MenuPick '^(New|新建)$' $h | Out-Null; Start-Sleep -Milliseconds 900
  $sub = @([W]::Tops('#32768')) | Where-Object { (MenuTexts $_) -match 'Text Document' } | Select-Object -First 1
  if (-not $sub) { Log 'no New submenu'; CloseMenus; return }
  MenuPick '^Text Document$' $sub | Out-Null; Start-Sleep -Seconds 2
}
# On Windows' own desktop: an icon deleted by its key, brought back by Ctrl+Z.
function UnDesktop($what) {
  $n = 'un desk.txt'; Set-Content -LiteralPath "$PfDesk\$n" 'x'; Start-Sleep -Milliseconds 1500
  $sh = New-Object -ComObject Shell.Application; $hh = 0
  $doc = $sh.Windows().FindWindowSW(0, 0, 8, [ref]$hh, 1).Document
  $p = FreeSpot 780 480; [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 500
  $doc.SelectItem($sh.NameSpace($PfDesk).ParseName($n), 29); Start-Sleep -Milliseconds 300
  [G]::Press(0x2E); $gone = UnWait $n $false
  if (-not $gone) { $sh.NameSpace($PfDesk).ParseName($n).InvokeVerb('delete') }
  # The delete's own window (never shown) can keep the keyboard for a moment, on Windows 10 longest.
  Start-Sleep -Seconds 1; [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 500
  Chord 0x11 0x5A; $back = UnWait $n $true
  Check "$($what): Delete and Ctrl+Z work on Windows' desktop" ($gone -and $back) "Delete deleted it: $gone; Ctrl+Z brought it back: $back; in front: $(Fg)"
  Remove-Item -LiteralPath "$PfDesk\$n" -ErrorAction SilentlyContinue; Start-Sleep -Milliseconds 500
}
function UnFence($what) {
  $n = 'un fence.txt'; Set-Content -LiteralPath "$PfDesk\$n" 'x'; Start-Sleep -Seconds 2
  Pf item move "$PfDesk\$n" --to UA | Out-Null; Start-Sleep -Milliseconds 800
  $p = ItemPt 'UA' 'un fence'; [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 400
  [G]::Press(0x2E); $gone = UnWait $n $false; Start-Sleep -Seconds 1
  $w = (PfFence 'UA').windowRect; [G]::Click($w.x + 40, $w.y + 14); Start-Sleep -Milliseconds 500
  Chord 0x11 0x5A; $back = UnWait $n $true
  Check "$($what): Delete and Ctrl+Z work in a fence" ($gone -and $back) "Delete deleted it: $gone; Ctrl+Z brought it back: $back"
  Remove-Item -LiteralPath "$PfDesk\$n" -ErrorAction SilentlyContinue; Start-Sleep -Milliseconds 500
}
function UnBegin() {
  if (Get-Process pecofence -ErrorAction SilentlyContinue) { PfQuit }
  UnMade | Remove-Item -Recurse; Get-ChildItem $PfDesk -Filter 'un *' | Remove-Item
  UnExplorer
  PfStart; CloseNotice | Out-Null; Pf settings set featureTips false | Out-Null
  if (-not (PfFence 'UA')) { ClearFences | Out-Null; Pf fence create --title UA --rect '300,160,420,260' | Out-Null }
  foreach ($r in @(Rules)) { Pf rule remove $r.id | Out-Null }
}
# 查看 › 显示桌面图标 in Windows' own menu.
function UnWindowsMenu() {
  $p = FreeSpot 780 480
  [G]::KeyDown(0x10); [G]::RClick($p[0], $p[1]); [G]::KeyUp(0x10)
  $h = MenuWin 6; Start-Sleep -Milliseconds 400
  MenuPick '^View$' $h | Out-Null; Start-Sleep -Milliseconds 900
  $sub = @([W]::Tops('#32768')) | Where-Object { (MenuTexts $_) -match 'Show desktop icons' } | Select-Object -First 1
  if (-not $sub) { Log 'no View submenu'; CloseMenus; return }
  MenuPick 'Show desktop icons' $sub | Out-Null; Start-Sleep -Seconds 2
}
. C:\pf\kit\deskicons.ps1
function UnInbox() { return @(PfJson fence list) | Where-Object { $_ -and $_.kind -eq 'inbox' } | Select-Object -First 1 }
function UnPlaces() {
  $f = PfJson fence get (UnInbox).id; if ($f.fence) { $f = $f.fence }
  return "Windows: $((@([DeskIcons]::List()) | Where-Object { $_ -notmatch 'New ' } | Sort-Object) -join '; ') / PecoFence: $($f.desktopCells | ConvertTo-Json -Compress)"
}
CloseWindows
foreach ($way in 'Esc', 'Enter', 'a click beside', 'a second new file', 'a typed name') {
  Case "the name box ended by $way, then PecoFence ends"
  UnBegin; UnNew
  switch ($way) {
    'Esc' { [G]::Press(0x1B) }
    'Enter' { [G]::Press(0x0D) }
    'a click beside' { $p = FreeSpot 1200 700; [G]::Click($p[0], $p[1]) }
    'a second new file' { [G]::Press(0x1B); Start-Sleep -Milliseconds 700; UnNew; [G]::Press(0x1B) }
    'a typed name' { [G]::Type('New typed'); [G]::Press(0x0D) }
  }
  Start-Sleep -Seconds 1
  $made = @(UnMade | ForEach-Object { $_.Name })
  Check "$($way): the new file stays" ($made.Count -eq $(if ($way -match 'second') { 2 } else { 1 }) -and ($way -notmatch 'typed' -or $made[0] -eq 'New typed.txt')) ($made -join ', ')
  UnFence "$way, PecoFence still runs"
  PfQuit; Start-Sleep -Seconds 1
  UnDesktop $way
  PfStart; UnFence "$way, PecoFence started again"
}

Case "the icons back by 「临时显示 Windows 桌面」"
UnBegin; UnNew; [G]::Press(0x1B); Start-Sleep -Milliseconds 700
Pf windows-desktop start | Out-Null; Start-Sleep -Seconds 2
UnDesktop "Windows' desktop shown for a while"
Pf windows-desktop end | Out-Null; Start-Sleep -Seconds 2
UnFence 'the fences back'

foreach ($by in 'the setting', "Windows' own menu") {
  Case "the icons back by $by"
  UnBegin; Pf fence set (UnInbox).id freePlacement true | Out-Null; Start-Sleep -Seconds 1
  UnNew
  Check "$($by): the new file has PecoFence's name box" ((WaitWin 'PecoFence.Rename' 3) -ne [IntPtr]::Zero) (Fg)
  [G]::Press(0x1B); Start-Sleep -Milliseconds 700
  $places = UnPlaces
  if ($by -eq 'the setting') { Pf settings set hideRealIcons false | Out-Null; Start-Sleep -Seconds 2 } else { UnWindowsMenu }
  $shown = [G]::IsWindowVisible([Un]::List())
  $now = UnPlaces
  Check "$($by): the icons show and keep their places" ($shown -and $now -eq $places -and $now -match 'Windows: .+ / PecoFence: \{.+') "shown $shown; before $places; after $now"
  UnDesktop $by
  if ($by -eq 'the setting') { Pf settings set hideRealIcons true | Out-Null; Start-Sleep -Seconds 2 } else { UnWindowsMenu }
  UnFence "$by, hidden again"
}

Case 'the icons back by the watchdog'
UnBegin; UnNew; [G]::Press(0x1B); Start-Sleep -Milliseconds 700
Get-Process pecofence | Stop-Process -Force; Start-Sleep -Seconds 5
UnDesktop 'after PecoFence was ended from outside'
UnMade | Remove-Item -Recurse
