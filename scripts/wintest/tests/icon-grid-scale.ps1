# The first start gives each loose icon the column and row it has on Windows' desktop, also after the
# scale of the screen was changed since the sign-in (自由摆放). The distance between two icons that Explorer
# names can be that of a scale the screen had before (Windows 11: when the scale alone changed); up to 0.5.6
# PecoFence corrected it by the scale Explorer started at, which was wrong on Windows 10 after every
# change, and on Windows 11 when the size of the screen changed too.
#   tests/free-placement.sh --part S --steps icon-grid-scale.ps1       6 min: icons of 48, 96 and 32 px, five changes
#                                                                      of the session, a first start at each
#   WINTEST_NO_RDP=1 run.sh --box <console box> --var Part=M tests/icon-grid-scale.ps1     the desktop as it is,
#      after hyperv/vdd-two-monitors.ps1 --var First=2560x1440@150 --var Second=1920x1080@100
if (-not (Get-Variable Part -ErrorAction SilentlyContinue)) { $Part = 'S' }
. C:\pf\kit\deskicons.ps1
trap { PfTrap $_; continue }
$names = @(1..12 | ForEach-Object { "g$_.fpg" })

# Windows' icons stand column after column: the column and row of each on the first monitor.
function WinCells() {
  $h = @{}; $right = [Windows.Forms.SystemInformation]::PrimaryMonitorSize.Width
  foreach ($l in @([DeskIcons]::List())) { $p = $l -split '\|'; if ($names -contains $p[3] -and [int]$p[1] -lt $right) { $h[$p[3]] = @([int]$p[1], [int]$p[2]) } }
  $all = @([DeskIcons]::List() | ForEach-Object { $p = $_ -split '\|'; , @([int]$p[1], [int]$p[2]) } | Where-Object { $_[0] -lt $right })
  $xs = @($all | ForEach-Object { $_[0] } | Sort-Object -Unique); $ys = @($all | ForEach-Object { $_[1] } | Sort-Object -Unique)
  $script:Real = "$(if ($xs.Count -gt 1) { $xs[1] - $xs[0] } else { '?' }) x $($ys[1] - $ys[0])"
  $o = @{}; foreach ($n in $h.Keys) { $o[$n] = "$([array]::IndexOf($xs, $h[$n][0])),$([array]::IndexOf($ys, $h[$n][1]))" }
  return $o
}
# PecoFence takes the icon size of its first start from what Explorer saved, which it does when it ends.
$Bag = 'HKCU:\Software\Microsoft\Windows\Shell\Bags\1\Desktop'
function IconsOf([int]$size) { [DeskIcons]::SetIconSize($size) | Out-Null; Set-ItemProperty $Bag IconSize $size -Type DWord -ErrorAction SilentlyContinue }
$script:Ran = $false
function First([string]$what) {
  [DeskIcons]::SetFlags(1, 1) | Out-Null; Start-Sleep -Seconds 2; [DeskIcons]::SetFlags(1, 0) | Out-Null; Start-Sleep -Milliseconds 500
  $want = WinCells
  if ($script:Ran) { PfFresh } else { PfStart; $script:Ran = $true }
  Start-Sleep -Seconds 4
  $log = @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match 'cells taken from the Windows desktop' })[-1]
  $took = if ($log -match 'windows_spacing=\((\d+), (\d+)\)') { "$($Matches[1]) x $($Matches[2])" } else { '?' }
  $cw, $ch = if ($log -match ' cell=\((\d+), (\d+)\)') { [int]$Matches[1], [int]$Matches[2] } else { 80, 96 }
  # (A cell under a fence of the first start is not free: its icon goes to another one.)
  $fences = @(PfJson fence list | Where-Object { $_.kind -ne 'inbox' -and $_.windowRect } | ForEach-Object { $_.windowRect })
  function Under($cell) { $c = $cell -split ','; $x = [int]$c[0] * $cw; $y = [int]$c[1] * $ch; return @($fences | Where-Object { $_.x -lt $x + $cw + 8 -and $_.x + $_.w -gt $x -and $_.y -lt $y + $ch + 8 -and $_.y + $_.h -gt $y }).Count -gt 0 }
  $g = FenceGet inbox; $off = @(); $seen = 0
  foreach ($it in @(PfJson item list --fence inbox)) {
    if (-not $want.ContainsKey($it.fileName) -or (Under $want[$it.fileName])) { continue }
    $c = $g.desktopCells."$($it.id)"; $seen++
    if ("$($c[0]),$($c[1])" -ne $want[$it.fileName]) { $off += "$($it.fileName) $($c[0]),$($c[1]) for $($want[$it.fileName])" }
  }
  Check "$($what): each icon has the column and row it has on Windows' desktop" ($seen -ge 5 -and -not $off.Count) "icons $($script:Real) px apart, PecoFence took $took, Explorer names $(([DeskIcons]::Spacing() -split ' ')[0]); $seen icons, off: $($off -join '; ')"
  # (The screen changes without PecoFence: its windows would wait for Windows meanwhile.)
  PfQuit; Start-Sleep -Seconds 2
}
function Session([string]$want) {
  $before = [DeskIcons]::List() -join ' '
  Set-Content C:\pf\resize-want.txt $want -Encoding ASCII
  for ($k = 0; $k -lt 150 -and (Test-Path C:\pf\resize-want.txt); $k++) { Start-Sleep -Seconds 1 }
  # Explorer lays its icons out for the new screen seconds later (Server 2022: more than 6 now and then).
  for ($k = 0; $k -lt 40 -and ([DeskIcons]::List() -join ' ') -eq $before; $k++) { Start-Sleep -Seconds 1 }
  for ($k = 0; $k -lt 10; $k++) { $now = [DeskIcons]::List() -join ' '; Start-Sleep -Seconds 3; if (([DeskIcons]::List() -join ' ') -eq $now) { break } }
}

Case 'setup'
CloseWindows
foreach ($n in $names) { DeskFile $n | Out-Null }; Start-Sleep -Seconds 4
if ($Part -eq 'M') { Case 'two monitors'; First 'two monitors of different scales' }
else {
  Case 'the scale changes'
  First 'as the session began'
  foreach ($s in 96, 32) { IconsOf $s; First "icons of $s px" }
  Session '1600x900@150'; First 'icons of 32 px, the scale alone to 150 %'
  IconsOf 96; First 'icons of 96 px at 150 %'
  IconsOf 48; First 'the scale alone to 150 %'
  Session '1600x900@100'; First 'the scale alone back to 100 %'
  Session '2400x1350@150'; First 'the size and the scale to 150 %'
  Session '2400x1350@100'; First 'then the scale alone back to 100 %'
  Session '1600x900@100'
}
Case 'end'
IconsOf 48
PfQuit
foreach ($n in $names) { Remove-Item -LiteralPath (Join-Path $PfDesk $n) -Force -ErrorAction SilentlyContinue }
