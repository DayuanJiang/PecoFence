# The first start gives each loose icon the column and row it has on Windows' desktop, also after the
# scale of the screen was changed since the sign-in (自由摆放). The distance between two icons that Explorer
# names can be that of a scale the screen had before (Windows 11: when the scale alone changed); up to 0.5.6
# PecoFence corrected it by the scale Explorer started at, which was wrong on Windows 10 after every
# change, and on Windows 11 when the size of the screen changed too.
#   tests/free-placement.sh --part S --steps icon-grid-scale.ps1       5 min: five changes of the session, one
#                                                                      after the other, a first start at each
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
$script:Ran = $false
function First([string]$what) {
  if ($script:Ran) { PfQuit; Start-Sleep -Seconds 2 }
  [DeskIcons]::SetFlags(1, 1) | Out-Null; Start-Sleep -Seconds 2; [DeskIcons]::SetFlags(1, 0) | Out-Null; Start-Sleep -Milliseconds 500
  $want = WinCells
  if ($script:Ran) { PfFresh } else { PfStart; $script:Ran = $true }
  Start-Sleep -Seconds 4
  $g = FenceGet inbox; $off = @(); $seen = 0
  foreach ($it in @(PfJson item list --fence inbox)) {
    if (-not $want.ContainsKey($it.fileName)) { continue }
    $c = $g.desktopCells."$($it.id)"; $seen++
    if ("$($c[0]),$($c[1])" -ne $want[$it.fileName]) { $off += "$($it.fileName) $($c[0]),$($c[1]) for $($want[$it.fileName])" }
  }
  $log = @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match 'cells taken from the Windows desktop' })[-1]
  $took = if ($log -match 'windows_spacing=\((\d+), (\d+)\)') { "$($Matches[1]) x $($Matches[2])" } else { '?' }
  Check "$($what): each icon has the column and row it has on Windows' desktop" ($seen -ge 6 -and -not $off.Count) "icons $($script:Real) px apart, PecoFence took $took, Explorer names $(([DeskIcons]::Spacing() -split ' ')[0]); $seen icons, off: $($off -join '; ')"
}
function Session([string]$want) {
  Set-Content C:\pf\resize-want.txt $want -Encoding ASCII
  for ($k = 0; $k -lt 150 -and (Test-Path C:\pf\resize-want.txt); $k++) { Start-Sleep -Seconds 1 }; Start-Sleep -Seconds 6
}

Case 'setup'
CloseWindows
foreach ($n in $names) { DeskFile $n | Out-Null }; Start-Sleep -Seconds 4
if ($Part -eq 'M') { Case 'two monitors'; First 'two monitors of different scales' }
else {
  Case 'the scale changes'
  First 'as the session began'
  Session '1600x900@150'; First 'the scale alone to 150 %'
  Session '1600x900@100'; First 'the scale alone back to 100 %'
  Session '2400x1350@150'; First 'the size and the scale to 150 %'
  Session '2400x1350@100'; First 'then the scale alone back to 100 %'
  Session '1600x900@100'
}
Case 'end'
PfQuit
foreach ($n in $names) { Remove-Item -LiteralPath (Join-Path $PfDesk $n) -Force -ErrorAction SilentlyContinue }
