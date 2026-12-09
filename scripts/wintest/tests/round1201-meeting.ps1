# Issues round 2026-12-01: where two of its fixes meet in the same code.
#   M  GitHub #283 and feedback #254 (the fence window's size and hit code): a fence with
#      显示标题栏 → 不显示 that another program minimizes comes back at its place and size and still
#      has no title row; rolled up (it is its title row then) it comes back rolled up with the
#      row, and opens again without one.
#   S  feedback #267, feedback #251 and GitHub #284 (items and launching): in a folder fence on
#      a share, an icon is opened while Windows' menu object of the last icon menu is kept; the
#      open has its hidden owner, the program comes to the front, the fence goes on showing what
#      comes to the share, and the kept object holds no file.
#      Manual: it needs the share \\localhost\pfmeet, which the built-in Administrator makes:
#        box.sh ssh <box> "New-Item -ItemType Directory -Force C:\pf\meetshare | Out-Null; icacls C:\pf\meetshare /grant 'Everyone:(OI)(CI)F' | Out-Null; New-SmbShare -Name pfmeet -Path C:\pf\meetshare -FullAccess Everyone | Out-Null"
#      and afterwards: box.sh ssh <box> "Remove-SmbShare -Name pfmeet -Force; Remove-Item C:\pf\meetshare -Recurse -Force"
#   run.sh [--var Part=S] tests/round1201-meeting.ps1
if (-not $Part) { $Part = 'M' }
trap { PfTrap $_; continue }
Add-Type 'using System; using System.Runtime.InteropServices; public static class Rm { [DllImport("user32.dll")] public static extern bool ShowWindowAsync(IntPtr h, int c); [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr h, uint m, IntPtr w, IntPtr l); [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr h); [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr h); }'
function LogCount($regex) { return @(Get-Content (PfLogPath) -Encoding UTF8 -ErrorAction SilentlyContinue | Where-Object { $_ -match $regex }).Count }
# The window of fence $t: its rect, where its content and its plate start under its top edge.
function FenceWin($t) {
  $d = DumpOf $t
  $cy = -1; $inset = -1
  if ($d.raw -match ' content_y=(-?\d+)') { $cy = [int]$Matches[1] }
  if ($d.raw -match ' plate_inset=(-?\d+)') { $inset = [int]$Matches[1] }
  return [pscustomobject]@{ d = $d; cy = $cy; inset = $inset; h = $d.b - $d.t; rect = "$($d.l),$($d.t) $($d.r - $d.l)x$($d.b - $d.t)"; text = "window=$($d.l),$($d.t) $($d.r - $d.l)x$($d.b - $d.t) content_y=$cy plate_inset=$inset rolled=$($d.rolled)" }
}
# Minimizes the fence as another program would; what it is a second later.
function Minimize($t, $how) {
  $h = (FenceWin $t).d.hwnd
  $lines = LogCount 'fence minimized by another program.*restored=true|restored=true.*fence minimized by another program'
  if ($how -eq 'ShowWindow 7') { [void][Rm]::ShowWindowAsync($h, 7) } else { [void][Rm]::PostMessageW($h, 0x112, [IntPtr]0xF020, [IntPtr]::Zero) }
  Start-Sleep -Milliseconds 1200
  $after = FenceWin $t
  $new = (LogCount 'fence minimized by another program.*restored=true|restored=true.*fence minimized by another program') - $lines
  return [pscustomobject]@{ a = $after; iconic = [Rm]::IsIconic($h); lines = $new }
}

Case 'setup'
CloseWindows

if ($Part -match 'M') {
  foreach ($i in 1..3) { Set-Content "$PfDesk\rm-$i.txt" "rm$i" }
  PfStart -Script (DumpScript 250 20)
  ClearFences | Out-Null
  Pf settings set rollUp.hoverPeek false | Out-Null
  $wa = [Windows.Forms.Screen]::PrimaryScreen.WorkingArea
  $x0 = $wa.Left + [int]($wa.Width * 0.4); $y0 = $wa.Top + 120
  Pf fence create --title Bare --rect "$x0,$y0,420,240" | Out-Null
  Pf fence set Bare autoHeight false | Out-Null
  Pf item move "$PfDesk\rm-1.txt" "$PfDesk\rm-2.txt" "$PfDesk\rm-3.txt" --to Bare | Out-Null
  Pf fence set Bare titleOnHover never | Out-Null
  # Another program's window in front, clear of the fence.
  Start-Process notepad.exe
  Start-Sleep -Seconds 2
  [L]::MoveWindow((WaitWin 'Notepad' 5), $wa.Left + 40, $wa.Bottom - 340, 480, 300, $true) | Out-Null
  [G]::MoveTo($x0 - 220, $y0 + 300); Start-Sleep -Milliseconds 900
  $k = [Rm]::GetDpiForWindow([G]::FindWindowW('PecoFence.Fence', 'Bare')) / 96.0; $th = [int][math]::Round(36 * $k)

  Case 'M a fence without a title row is minimized by another program'
  $b = FenceWin 'Bare'
  Check 'M before: 不显示, the plate and the content start at the top edge' ($b.cy -eq 0 -and $b.inset -eq 0 -and -not $b.d.rolled) $b.text
  foreach ($how in 'ShowWindow 7', 'SC_MINIMIZE') {
    $m = Minimize 'Bare' $how
    Check "M $($how): a second later the fence is not minimized, and the log has its line" (-not $m.iconic -and $m.lines -eq 1) "minimized=$($m.iconic) lines=$($m.lines)"
    Check "M $($how): it has its place and size, and still no title row" ($m.a.rect -eq $b.rect -and $m.a.cy -eq 0 -and $m.a.inset -eq 0 -and -not $m.a.d.rolled) "before $($b.text) | after $($m.a.text)"
    Check "M $($how): it did not take the foreground" ((Fg) -notmatch '^PecoFence') "foreground $(Fg)"
  }
  # The first icon stands where the row was and takes the press; the top edge moves the fence.
  $ix = $b.d.l + [int](48 * $k); $iy = $b.d.t + [int](34 * $k)
  Check 'M afterwards the first icon takes a press at the top of the fence, and the top edge moves the fence' ((NcHit $b.d.hwnd $ix $iy) -eq 1 -and (NcHit $b.d.hwnd ([int](($b.d.l + $b.d.r) / 2)) ($b.d.t + 3)) -eq 2) "icon $(NcHit $b.d.hwnd $ix $iy) (1 = content), top edge $(NcHit $b.d.hwnd ([int](($b.d.l + $b.d.r) / 2)) ($b.d.t + 3)) (2 = moves it)"
  Shot 'M-restored'

  Case 'M rolled up, it is minimized'
  Pf fence roll Bare | Out-Null; Start-Sleep -Milliseconds 1200
  [G]::MoveTo($x0 - 220, $y0 + 300); Start-Sleep -Milliseconds 600
  $r = FenceWin 'Bare'
  Check 'M rolled: the window is the title row' ($r.d.rolled -and $r.h -eq $th -and $r.d.t -eq $b.d.t) "$($r.text) title row=$th px"
  $m = Minimize 'Bare' 'ShowWindow 7'
  Check 'M rolled and minimized: it comes back rolled up, as its title row, where it was' (-not $m.iconic -and $m.lines -eq 1 -and $m.a.d.rolled -and $m.a.rect -eq $r.rect) "minimized=$($m.iconic) lines=$($m.lines) before $($r.text) | after $($m.a.text)"
  $word = OcrText $m.a.d.l $m.a.d.t ($m.a.d.r - $m.a.d.l) $m.a.h 'M-rolled'
  Check 'M rolled and restored: the row shows the name' ($word -match 'Bare') "ocr='$word'"
  Shot 'M-rolled-restored'
  Pf fence unroll Bare | Out-Null; Start-Sleep -Milliseconds 1300
  [G]::MoveTo($x0 - 220, $y0 + 300); Start-Sleep -Milliseconds 600
  $o = FenceWin 'Bare'
  Check 'M opened again: the rect of before, no title row' (-not $o.d.rolled -and $o.rect -eq $b.rect -and $o.cy -eq 0 -and $o.inset -eq 0) "before $($b.text) | after $($o.text)"
  $files = @(@(PfJson item list --fence Bare) | Where-Object { $_ -and $_.fileName }).Count
  Check 'M the fence holds its three files' ($files -eq 3) "files=$files"
  Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process -Force
  PfQuit
  foreach ($i in 1..3) { Remove-Item "$PfDesk\rm-$i.txt" -Force -ErrorAction SilentlyContinue }
}

if ($Part -match 'S') {
  $Share = '\\localhost\pfmeet'
  $tag = Get-Random -Maximum 99999
  $dir = "$Share\rm-$tag"
  New-Item -ItemType Directory -Force $dir -ErrorAction SilentlyContinue | Out-Null
  Set-Content -LiteralPath "$dir\rm-report.txt" 'report' -ErrorAction SilentlyContinue
  Set-Content -LiteralPath "$dir\rm-notes.txt" 'notes' -ErrorAction SilentlyContinue
  Check 'S the share is there and takes files (the header says how it is made)' (Test-Path -LiteralPath "$dir\rm-notes.txt") "dir=$dir"
  PfStart
  Pf settings set featureTips false | Out-Null
  ClearFences | Out-Null
  $id = "$((PfJson fence create --portal $dir --title 'Shared' --rect '300,180,440,300').fence.id)"
  Start-Sleep -Seconds 3
  Pf fence set Shared sort name | Out-Null
  $null = PfWaitLog 'shell menu prewarmed|shell menu prewarm failed|shell menu not prewarmed' 60
  $names = { @(@(PfJson item list --fence $id) | Where-Object { $_ -and $_.fileName } | ForEach-Object { "$($_.fileName)" }) }
  Check 'S the fence shows the two files of the folder on the share' ((& $names).Count -eq 2) "files=$((& $names) -join ', ') folder=$((FenceGet $id).portal.path)"
  ParkMouse

  Case 'S an icon menu, closed without a choice: its menu object is kept'
  # Since 0.5.6 Windows' menu object is the shell helper's: it stays there until the rows of the
  # next icon menu went out (the helper's line "the menu before let go menu=N") or for five
  # minutes ("menu let go"). pecofence.exe's own line of 0.5.5 for it is gone with the object.
  $letGo = LogCount 'pecofence_shell: menu let go'
  $m = RClickItem 'Shared' 'rm-report'
  Start-Sleep -Milliseconds 700
  [G]::Press(0x1B); Start-Sleep -Milliseconds 500; CloseMenus
  Start-Sleep -Milliseconds 600
  $built = "$(@(PfLogAll | Where-Object { $_ -match 'pecofence_shell: build: answered' }) | Select-Object -Last 1)"
  $menuId = if ($built -match ' id=(\d+) ') { $Matches[1] } else { '' }
  Start-Sleep -Milliseconds 1200
  $gone = (LogCount "pecofence_shell: the menu before let go menu=$menuId ") + (LogCount 'pecofence_shell: menu let go') - $letGo
  Check 'S the menu came, and its object stays in the shell helper: no line says that it was let go' ($m -ne [IntPtr]::Zero -and $menuId -and $gone -eq 0) "menu=$m, the helper's menu $menuId; lines that it was let go: $gone"

  Case 'S the icon is opened while that object is kept'
  $owners = LogCount 'open: the owner of what Windows shows for it'
  $p = ItemPt 'Shared' 'rm-report'
  DoubleClick $p[0] $p[1]
  $np = $null; for ($i = 0; $i -lt 40 -and -not $np; $i++) { Start-Sleep -Milliseconds 250; $np = Get-Process notepad -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowTitle -match 'rm-report' } | Select-Object -First 1 }
  Start-Sleep -Milliseconds 800
  $owner = "$(@(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match 'open: the owner of what Windows shows for it' }) | Select-Object -Last 1)"
  Check 'S Notepad opens the file from the share and is in front' ([bool]$np -and (Fg) -match 'rm-report') "notepad=$([bool]$np) foreground $(Fg)"
  Check 'S the open had its hidden owner, which belonged to the fence in front' ((LogCount 'open: the owner of what Windows shows for it') - $owners -eq 1 -and $owner -match 'of_front=true') ($owner -replace '^.*? INFO ', '')

  Case 'S the fence goes on showing what comes to the share'
  ParkMouse
  Set-Content -LiteralPath "$dir\rm-late.txt" 'late'
  $sec = -1; $sw = [Diagnostics.Stopwatch]::StartNew()
  while ($sw.Elapsed.TotalSeconds -lt 75) { if ((& $names) -contains 'rm-late.txt') { $sec = [math]::Round($sw.Elapsed.TotalSeconds, 1); break }; Start-Sleep -Milliseconds 700 }
  Check 'S a file that comes later shows in the fence within the minute' ($sec -ge 0) "after $sec s; files=$((& $names) -join ', ')"
  $refreshed = "$(@(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match 'portal refreshed' }) | Select-Object -Last 1)"
  Check 'S the log names the folder as one on a share' ($refreshed -match 'place="?(unc|network)') ($refreshed -replace '^.*? INFO ', '')

  Case 'S the kept object holds no file; a second menu and an open from it'
  Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process -Force
  Start-Sleep -Milliseconds 800
  Rename-Item -LiteralPath "$dir\rm-report.txt" 'rm-report-2.txt' -ErrorAction SilentlyContinue
  $renamed = Test-Path -LiteralPath "$dir\rm-report-2.txt"
  Remove-Item -LiteralPath "$dir\rm-report-2.txt" -Force -ErrorAction SilentlyContinue
  $gone = -not (Test-Path -LiteralPath "$dir\rm-report-2.txt") -and -not (Test-Path -LiteralPath "$dir\rm-report.txt")
  Check 'S the file whose menu is kept can be renamed and deleted on the share' ($renamed -and $gone) "renamed=$renamed deleted=$gone"
  $sw = [Diagnostics.Stopwatch]::StartNew()
  while ($sw.Elapsed.TotalSeconds -lt 75 -and (& $names) -contains 'rm-report.txt') { Start-Sleep -Milliseconds 700 }
  Check 'S the fence no longer shows it' ((& $names) -notcontains 'rm-report.txt') "files=$((& $names) -join ', ')"
  # The menu of another icon; Enter takes its first entry, 打开.
  $owners = LogCount 'open: the owner of what Windows shows for it'
  $m = RClickItem 'Shared' 'rm-notes'
  Start-Sleep -Milliseconds 700
  [G]::Press(0x28); Start-Sleep -Milliseconds 200; [G]::Press(0x0D)
  $np = $null; for ($i = 0; $i -lt 40 -and -not $np; $i++) { Start-Sleep -Milliseconds 250; $np = Get-Process notepad -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowTitle -match 'rm-notes' } | Select-Object -First 1 }
  Start-Sleep -Milliseconds 800
  Check 'S 打开 in the menu of another icon opens it in front, with an owner of its own' ($m -ne [IntPtr]::Zero -and [bool]$np -and (Fg) -match 'rm-notes' -and (LogCount 'open: the owner of what Windows shows for it') - $owners -eq 1) "menu=$m notepad=$([bool]$np) foreground $(Fg)"
  Check 'S the menu object of the first icon stayed until this menu''s rows went out' ($menuId -and (LogCount "pecofence_shell: the menu before let go menu=$menuId ") -eq 1) "lines 'the menu before let go menu=$menuId': $(LogCount "pecofence_shell: the menu before let go menu=$menuId ")"
  Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process -Force
  $sw = [Diagnostics.Stopwatch]::StartNew()
  PfQuit
  Check 'S PecoFence ends at once with a menu object kept' ($sw.Elapsed.TotalSeconds -lt 15 -and -not (Get-Process pecofence -ErrorAction SilentlyContinue)) "after $([math]::Round($sw.Elapsed.TotalSeconds, 1)) s"
  Remove-Item -LiteralPath $dir -Recurse -Force -ErrorAction SilentlyContinue
}

Case 'end'
CloseWindows
