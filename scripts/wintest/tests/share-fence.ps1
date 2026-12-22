# A folder fence on a share takes a change at once (round 2026-12-07). A fence that shows the ROOT of a share
# (\\server\share) took no change its watch reported: the folder a changed file is in came out as \\server\share\
# (the share's root directory) and was compared with the fence's \\server\share, so the fence waited for the pass
# that lists every share once a minute: a file that came alone had its icon after up to a minute (15 s and 61 s
# in the first measurement), where a fence on a subfolder of the same share, or on a local folder, had it within
# a second.
# The steps need a share \\localhost\pfnb that pf may write to; an Administrator makes it before the job:
#   box.sh ssh <box> 'New-Item -ItemType Directory -Force C:/pf/Share-pfnb | Out-Null; New-SmbShare -Name pfnb -Path C:/pf/Share-pfnb -FullAccess Everyone | Out-Null; icacls C:/pf/Share-pfnb /grant "Users:(OI)(CI)M" | Out-Null'
# Two fences (the share's root, a subfolder of it) and an Explorer window on the root; for one new file, 24 new
# files, a rename and a delete the steps write the change and poll every 200 ms until PecoFence's fence and
# Explorer's window show it. One row each in share-fence.txt: ms until the fence has it, ms until Explorer has it.
#   Part S (a debug build): every listing of a share takes 3 s longer (PECOFENCE_TEST_SLOW_SHARE_MS): the icon comes
#   that much later and the fences go on answering.
trap { PfTrap $_; continue }
if (-not $Part) { $Part = 'A' }
$SfShare = '\\localhost\pfnb'; $SfSub = "$SfShare\sf-sub"
$script:SfRows = @()
if (-not (Test-Path $SfShare)) {
  Case 'the share'
  Check 'the share \\localhost\pfnb is there (an Administrator makes it before the job)' $false 'see the head of share-fence.ps1'
  return
}
function SfClean() {
  Get-ChildItem -LiteralPath $SfShare -Filter 'sf-*' -File -ErrorAction SilentlyContinue | Remove-Item -Force -ErrorAction SilentlyContinue
  Get-ChildItem -LiteralPath $SfSub -ErrorAction SilentlyContinue | Remove-Item -Force -ErrorAction SilentlyContinue
}
function SfFence([string]$title) { return @(@(PfJson item list --fence $title) | Where-Object { $_ } | ForEach-Object { ("$($_.path)" -split '\\')[-1] }) }
function SfExplorerWin() { return (@([W]::Tops('CabinetWClass') | Where-Object { [W]::Title($_) -match 'pfnb' }) | Select-Object -First 1) }
# The number of items Explorer's window says it shows (its status bar: "28 items"); -1 when it is not found.
function SfExplorerCount($h) {
  if (-not $h) { return -1 }
  $root = [Windows.Automation.AutomationElement]::FromHandle($h)
  $cond = New-Object Windows.Automation.PropertyCondition([Windows.Automation.AutomationElement]::ControlTypeProperty, [Windows.Automation.ControlType]::Text)
  try { foreach ($e in @($root.FindAll([Windows.Automation.TreeScope]::Descendants, $cond))) { if ("$($e.Current.Name)" -match '^(\d+) items?\b') { return [int]$Matches[1] } } } catch { }
  return -1
}
function SfExplorer($h) {
  if (-not $h) { return @() }
  $root = [Windows.Automation.AutomationElement]::FromHandle($h)
  $cond = New-Object Windows.Automation.PropertyCondition([Windows.Automation.AutomationElement]::ControlTypeProperty, [Windows.Automation.ControlType]::ListItem)
  try { return @($root.FindAll([Windows.Automation.TreeScope]::Descendants, $cond) | ForEach-Object { $_.Current.Name }) } catch { return @() }
}
# Polls until every name of $want is in the fence $title (or, with -Gone, none is) and until Explorer's window has
# the same; the two times in ms, -1 for one that did not come within $sec.
function SfWait([string]$title, [string[]]$want, $win, [int]$sec = 90, [switch]$Gone, [int]$ExCount = -1) {
  $sw = [Diagnostics.Stopwatch]::StartNew(); $pf = -1; $ex = -1
  $bases = @($want | ForEach-Object { [IO.Path]::GetFileNameWithoutExtension($_) })
  while ($sw.Elapsed.TotalSeconds -lt $sec -and ($pf -lt 0 -or ($win -and $ex -lt 0))) {
    if ($pf -lt 0) { $have = SfFence $title; $n = @($want | Where-Object { $have -contains $_ }).Count; if (($Gone -and $n -eq 0) -or (-not $Gone -and $n -eq $want.Count)) { $pf = $sw.ElapsedMilliseconds } }
    if ($win -and $ex -lt 0 -and $ExCount -ge 0) { if ((SfExplorerCount $win) -eq $ExCount) { $ex = $sw.ElapsedMilliseconds } }
    elseif ($win -and $ex -lt 0) { $names = SfExplorer $win; $n = @($bases | Where-Object { $b = $_; @($names | Where-Object { $_ -eq $b -or $_ -like "$b.*" }).Count -gt 0 }).Count; if (($Gone -and $n -eq 0) -or (-not $Gone -and $n -eq $bases.Count)) { $ex = $sw.ElapsedMilliseconds } }
    Start-Sleep -Milliseconds 150
  }
  if ($win -and $ex -lt 0) { Log "Explorer's window at the end: $(SfExplorerCount $win) items by its status bar; list: $((SfExplorer $win) -join ', ')" }
  return @($pf, $ex)
}
function SfRow([string]$what, $t, [int]$limit) {
  $row = "$what | the fence has it after $($t[0]) ms | Explorer's window after $($t[1]) ms"
  Log $row; $script:SfRows += $row
  Check "$what, the fence shows it within $limit ms" ($t[0] -ge 0 -and $t[0] -le $limit) $row
}
if ($Part -match 'A') {
  Case 'A setup'
  if (PfAlive) { PfQuit }
  Remove-Item -Recurse -Force "$PfApp\config" -ErrorAction SilentlyContinue
  New-Item -ItemType Directory -Force $SfSub | Out-Null
  SfClean
  foreach ($i in 1..3) { [IO.File]::WriteAllText("$SfShare\sf-there$i.txt", 't'); [IO.File]::WriteAllText("$SfSub\sub-there$i.txt", 't') }
  PfStart -Lang ''
  Pf fence create --portal $SfShare --title SfRoot --rect '300,100,500,300' | Out-Null
  Pf fence create --portal $SfSub --title SfSub --rect '300,450,500,250' | Out-Null
  Start-Process explorer.exe -ArgumentList $SfShare
  $win = $null; for ($i = 0; $i -lt 50 -and -not $win; $i++) { Start-Sleep -Milliseconds 300; $win = SfExplorerWin }
  Start-Sleep -Seconds 5
  $there = SfFence 'SfRoot'
  Check 'A the fence on the share''s root lists what is there, and Explorer''s window is open' (@($there | Where-Object { $_ -like 'sf-there*' }).Count -eq 3 -and [bool]$win) "fence: $($there -join ', '); Explorer window: $([bool]$win), its items: $((SfExplorer $win) -join ', ')"
  Case 'A changes in the root of the share'
  $n0 = SfExplorerCount $win
  Log "Explorer's window shows $n0 items before the changes"
  [IO.File]::WriteAllText("$SfShare\sf-one.txt", 'one')
  SfRow 'one new file in the share''s root' (SfWait 'SfRoot' @('sf-one.txt') $win -ExCount ($n0 + 1)) 3000
  Start-Sleep -Seconds 3
  Rename-Item -LiteralPath "$SfShare\sf-one.txt" -NewName 'sf-renamed.txt'
  SfRow 'a file of the share''s root renamed' (SfWait 'SfRoot' @('sf-renamed.txt') $win) 3000
  Start-Sleep -Seconds 3
  Remove-Item -LiteralPath "$SfShare\sf-renamed.txt" -Force
  SfRow 'a file of the share''s root deleted' (SfWait 'SfRoot' @('sf-renamed.txt') $win -Gone -ExCount $n0) 3000
  Start-Sleep -Seconds 3
  $many = @(1..24 | ForEach-Object { 'sf-many{0:D2}.txt' -f $_ }); foreach ($n in $many) { [IO.File]::WriteAllText("$SfShare\$n", 'm') }
  SfRow '24 new files in the share''s root' (SfWait 'SfRoot' $many $win -ExCount ($n0 + 24)) 3000
  Case 'A changes in a subfolder of the share'
  [IO.File]::WriteAllText("$SfSub\sub-one.txt", 'one')
  SfRow 'one new file in a subfolder of the share' (SfWait 'SfSub' @('sub-one.txt') $null) 3000
  $stalls = @(Get-Content (PfLogPath) -Encoding UTF8 | ForEach-Object { if ($_ -match 'UI thread responding again ms=(\d+)') { [int]$Matches[1] } })
  $reads = @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match 'folder on a share is read again .* by="change"' }).Count
  Log "A share listings after a change its watch reported: $reads; hang records: $($stalls -join ', ')"
  Check 'A the changes were taken from the share''s watch, and the UI thread answered' ($reads -ge 4 -and $stalls.Count -eq 0) "listings by a change: $reads; hang records: $($stalls -join ', ')"
  @([W]::Tops('CabinetWClass') | Where-Object { [W]::Title($_) -match 'pfnb' }) | ForEach-Object { [L]::PostMessageW($_, 0x10, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null }
  PfQuit
  SfClean
}
if ($Part -match 'S') {
  Case 'S a share that is slow to list'
  if (PfAlive) { PfQuit }
  Remove-Item -Recurse -Force "$PfApp\config" -ErrorAction SilentlyContinue
  SfClean
  $env:PECOFENCE_TEST_SLOW_SHARE_MS = '3000'
  PfStart -Lang ''
  Pf fence create --portal $SfShare --title SfRoot --rect '300,100,500,300' | Out-Null
  Start-Sleep -Seconds 8
  [IO.File]::WriteAllText("$SfShare\sf-slow.txt", 'slow')
  $sw = [Diagnostics.Stopwatch]::StartNew(); $worst = 0; $at = -1
  while ($sw.Elapsed.TotalSeconds -lt 30 -and $at -lt 0) {
    $c = [Diagnostics.Stopwatch]::StartNew(); $have = SfFence 'SfRoot'; $ms = $c.ElapsedMilliseconds; if ($ms -gt $worst) { $worst = $ms }
    if ($have -contains 'sf-slow.txt') { $at = $sw.ElapsedMilliseconds }
    Start-Sleep -Milliseconds 100
  }
  $env:PECOFENCE_TEST_SLOW_SHARE_MS = ''
  $stalls = @(Get-Content (PfLogPath) -Encoding UTF8 | ForEach-Object { if ($_ -match 'UI thread responding again ms=(\d+)') { [int]$Matches[1] } })
  $row = "one new file while every listing of the share takes 3 s longer | the fence has it after $at ms | the command line's slowest answer meanwhile $worst ms | hang records: $(if ($stalls.Count) { $stalls -join ', ' } else { 'none' })"
  Log $row; $script:SfRows += $row
  Check 'S the icon comes when the slow listing is done, and the fences answer meanwhile' ($at -ge 2500 -and $at -le 6000 -and $worst -lt 500 -and $stalls.Count -eq 0) $row
  PfQuit
  SfClean
}
[IO.File]::WriteAllLines("$PfRun\share-fence.txt", [string[]]$script:SfRows)
Copy-Item "$PfRun\share-fence.txt" "$PfShots\share-fence.txt" -ErrorAction SilentlyContinue
