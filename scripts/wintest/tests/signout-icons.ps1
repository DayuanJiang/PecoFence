# A real end of the session while PecoFence runs with Windows' own desktop icons hidden (round
# 2026-12-07). PecoFence hands Explorer the request to show them again and ends without waiting for
# the answer, so the proof is the desktop after signing in again: the icons are there and Explorer's
# "Show desktop icons" is on. Only a Hyper-V guest can do it (the job ends with the session):
#   run-hyperv.sh --vm PF-Win11-2 --var Part=out [--var How=signout|restart|busy] tests/signout-icons.ps1 \
#     @signin --var Part=back tests/signout-icons.ps1          (How=restart signs in by itself: no @signin)
# (--var goes to every steps file of a run: give each part as a copy with its variables set, or two runs.)
#   Part=out   PecoFence starts (first run, the icons hidden), then the session ends: How=signout
#              "shutdown /l"; How=restart "shutdown /r /t 0"; How=busy 1,500 files are written onto the
#              desktop and the sign-out follows at once, with Explorer still taking them in.
#   Part=back  after signing in again: Windows' icons show, HideIcons is 0, no PecoFence runs.
# The app's log of the part "out" is in that job's logs folder (the line "desktop icons toggle handed
# to Explorer").
if (-not (Get-Variable Part -ErrorAction SilentlyContinue)) { $Part = 'out' }
if (-not (Get-Variable How -ErrorAction SilentlyContinue)) { $How = 'signout' }
$PfAllowLogErrors = $true
function HideIconsValue() { return "$((Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced' -ErrorAction SilentlyContinue).HideIcons)" }
function Until([scriptblock]$Done, $Sec) {
  $sw = [Diagnostics.Stopwatch]::StartNew()
  while ($sw.Elapsed.TotalSeconds -lt $Sec) { if (& $Done) { return [int]$sw.ElapsedMilliseconds }; Start-Sleep -Milliseconds 100 }
  return -1
}
if ($Part -eq 'out') {
  Case "PecoFence runs with Windows' icons hidden, then the session ends ($How)"
  if (-not [W]::IconsVisible()) { [W]::ToggleIcons(); $null = Until { [W]::IconsVisible() } 10 }
  $before = "icons visible=$([W]::IconsVisible()), HideIcons=$(HideIconsValue)"
  PfStart -Lang 'zh-CN'
  Start-Sleep -Seconds 4
  CloseNotice | Out-Null
  $null = Until { -not [W]::IconsVisible() } 10
  Check 'PecoFence shows its fences and Windows'' icons are hidden' ((VisFences) -gt 0 -and -not [W]::IconsVisible()) "before the start: $before; now: fences $(VisFences), icons visible=$([W]::IconsVisible()), HideIcons=$(HideIconsValue)"
  Shot 'before'
  if ($How -eq 'busy') {
    foreach ($i in 1..1500) { [IO.File]::WriteAllText("$PfDesk\pcso-$i.txt", 'x') }
    Log 'busy: 1,500 files written onto the desktop, the sign-out follows at once'
  }
  Log "the session ends now: $How"
  # The job ends with the session: nothing after this line runs for sure.
  if ($How -eq 'restart') { & shutdown.exe /r /t 0 } else { & shutdown.exe /l }
  Start-Sleep -Seconds 180
}
if ($Part -eq 'back') {
  Case 'signed in again'
  $ms = Until { [W]::IconsVisible() } 30
  Start-Sleep -Seconds 2
  $shown = [W]::IconsVisible(); $hide = HideIconsValue; $pf = PfAlive
  Shot 'back'
  Check 'Windows'' desktop icons are back after signing in again' ($shown -and $hide -ne '1') "icons visible=$shown ($ms ms after this job looked first), HideIcons=$hide, PecoFence running=$pf, session up $([int]((Get-Date) - (Get-Process explorer | Sort-Object StartTime | Select-Object -First 1).StartTime).TotalSeconds) s"
  Get-ChildItem -LiteralPath $PfDesk -Filter 'pcso-*.txt' -ErrorAction SilentlyContinue | Remove-Item -Force -ErrorAction SilentlyContinue
}
