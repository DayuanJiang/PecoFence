# Virtual desktops with a picture each: while the desktops' pictures differ, a check on the UI thread
# follows a switch for the wallpaper ten times a second (TIMER_DESKTOP_ID). It takes the current desktop
# from the thread that keeps the virtual desktops read (wallpaper::desktop_id_kept), which reads when
# Windows says that a value under Explorer's key changed; the UI thread reads no registry for it.
# Explorer keeps a desktop's own picture in Desktops\{id}\Wallpaper: the steps write that value for the
# second desktop (what Settings' "set for desktop 2" does) and take it back at the end.
#   run.sh tests/vd-wallpapers.ps1      (release build, about 1 minute)

function LogTime($line) { if ($line -match '^\S+T(\d\d):(\d\d):(\d\d\.\d+)Z') { return [int]$Matches[1] * 3600000 + [int]$Matches[2] * 60000 + [double]$Matches[3] * 1000 }; return $null }
function Lines($regex) { return @(PfLogAll | Where-Object { $_ -match $regex }) }
# After a switch: the UI thread's line, and how long after the keeping thread's reading it came.
function SwitchSeen($before) {
  for ($i = 0; $i -lt 25 -and (Lines 'desktop identity changed; checking wallpaper').Count -le $before; $i++) { Start-Sleep -Milliseconds 200 }
  $ui = Lines 'desktop identity changed; checking wallpaper' | Select-Object -Last 1
  $read = Lines 'virtual desktops: another reading off the UI thread' | Select-Object -Last 1
  $ms = if ($ui -and $read) { [math]::Round((LogTime $ui) - (LogTime $read)) } else { $null }
  return @((Lines 'desktop identity changed; checking wallpaper').Count, $ms)
}

Case 'setup'
CloseWindows
GreyWallpaper
VdTwo 'One' 'Two'
$ids = @(VdIds)
Check 'two desktops, the first one current' ($ids.Count -eq 2 -and (VdCurrent) -eq $ids[0]) (VdState)
$key2 = "$VdKey\Desktops\{$($ids[1])}"
$was1 = (Get-ItemProperty "$VdKey\Desktops\{$($ids[0])}" -ErrorAction SilentlyContinue).Wallpaper
$was2 = (Get-ItemProperty $key2 -ErrorAction SilentlyContinue).Wallpaper
$picture = @('C:\Windows\Web\Screen\img100.jpg', 'C:\Windows\Web\Wallpaper\Windows\img0.jpg', 'C:\Windows\Web\Screen\img101.jpg') | Where-Object { (Test-Path $_) -and $_ -ne $was1 } | Select-Object -First 1
Log "pictures before: desktop 1 '$was1', desktop 2 '$was2'; desktop 2 gets '$picture'"
PfStart
Pf fence create --title Plain --rect '80,80,420,240' | Out-Null
Start-Sleep -Seconds 3
$started = Lines 'virtual desktops: read off the UI thread from here on' | Select-Object -Last 1
Check 'the thread that keeps the virtual desktops started' ($started -match 'started=true') $started

Case 'the second desktop gets a picture of its own'
if (-not (Test-Path $key2)) { New-Item $key2 -Force | Out-Null }
Set-ItemProperty $key2 Wallpaper $picture
$differ = PfWaitLog 'virtual desktop wallpapers desktops_differ=true' 10
Check 'the pictures differ: the check for the wallpaper runs' ([bool]$differ) "$differ"

Case 'switches are followed from the value the thread keeps'
$n0 = (Lines 'desktop identity changed; checking wallpaper').Count
VdRight
$a = SwitchSeen $n0
Check 'Win+Ctrl+Right: the UI thread sees the other desktop within 300 ms of the reading' ($a[0] -eq $n0 + 1 -and $a[1] -ne $null -and $a[1] -ge 0 -and $a[1] -le 300) "lines $($a[0]), ms after the reading $($a[1]); $(VdState)"
VdLeft
$b = SwitchSeen $a[0]
Check 'Win+Ctrl+Left: again' ($b[0] -eq $a[0] + 1 -and $b[1] -ne $null -and $b[1] -ge 0 -and $b[1] -le 300) "lines $($b[0]), ms after the reading $($b[1]); $(VdState)"

Case 'the picture is taken back'
if ($was2) { Set-ItemProperty $key2 Wallpaper $was2 } else { Remove-ItemProperty $key2 Wallpaper -ErrorAction SilentlyContinue }
$same = PfWaitLog 'virtual desktop wallpapers desktops_differ=false' 10
Check 'the pictures are the same again: the check stops' ([bool]$same) "$same"
$n1 = (Lines 'desktop identity changed; checking wallpaper').Count
VdRight; Start-Sleep -Seconds 1; VdLeft; Start-Sleep -Seconds 1
Check 'no check for the wallpaper at a switch now' ((Lines 'desktop identity changed; checking wallpaper').Count -eq $n1) "lines $((Lines 'desktop identity changed; checking wallpaper').Count), before $n1"

Case 'cleanup'
PfQuit
VdOnlyOne
ClearPfNotices
