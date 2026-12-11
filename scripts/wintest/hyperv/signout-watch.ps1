param([string]$VM, [string]$Tag, [int]$MaxSec = 600)
# Watches a real sign-out inside a Hyper-V guest from outside the user's session (round 2026-12-08: is a
# sign-out held up by PecoFence?). Runs on the PC beside run-hyperv.sh; over PowerShell Direct (session 0)
# it writes a row whenever a process of interest comes or goes (pecofence*, explorer, LogonUI, shutdown, ...),
# when the user's session has no process left and when LogonUI.exe of a new session starts (the sign-in
# screen), with the guest's clock; and it saves a picture of the guest's screen every 0.75 s into
# %TEMP%\pf-pc-checks\watch-<Tag> (desktop, "Signing out", sign-in screen; "This app is preventing ..."
# would show there). It ends 3 s after the sign-in screen or after MaxSec.
# pf's password in the guests is not in the repo: it comes on standard input, one line, from the private settings.
#   on the dev box, in one chain:  . ~/.config/pecofence-wintest/config.sh
#                                  printf '%s\n' "$WINTEST_HV_PASSWORD" | ssh win "powershell -NoProfile -ExecutionPolicy Bypass -File <this file on the PC> -VM PF-Win10 -Tag run1" > run1.watch.txt &
#                                  run-hyperv.sh --vm PF-Win10 ... steps-that-sign-out.ps1 @signin steps-after.ps1 ;  wait
# The steps log "the session ends now" right before "shutdown /l": that line's time is the start, the row
# "+ LogonUI|<pid>|session N" of the new session the end. A run must go on after the sign-out (@signin and
# one more steps file): the checkpoint's restore ends the watch otherwise. Measured on the guests with no
# PecoFence: 5.8 to 6.1 s (Windows 11 26300), 0.7 to 1.0 s (Windows 10 19045); the same with PecoFence.
[Console]::OutputEncoding = [Text.Encoding]::UTF8
$ProgressPreference = 'SilentlyContinue'
Add-Type -AssemblyName System.Drawing
$pfPassword = [Console]::In.ReadLine()
if (-not $pfPassword) { 'no password on standard input: WINTEST_HV_PASSWORD of the private config.sh, see the lines above'; exit 2 }
$cred = New-Object PSCredential('pf', (ConvertTo-SecureString $pfPassword -AsPlainText -Force))
$dir = Join-Path $env:TEMP "pf-pc-checks\watch-$Tag"
New-Item -ItemType Directory -Force $dir | Out-Null
function Say($t) { "{0} {1}" -f (Get-Date -Format 'HH:mm:ss.fff'), $t }
$s = $null
for ($i = 0; $i -lt 150 -and -not $s; $i++) {
  if ((Get-VM $VM).State -eq 'Running') { try { $s = New-PSSession -VMName $VM -Credential $cred -ErrorAction Stop } catch { Start-Sleep -Seconds 3 } } else { Start-Sleep -Seconds 2 }
}
if (-not $s) { Say 'no PowerShell Direct session'; exit 1 }
Say "watching $VM"
$job = Invoke-Command -Session $s -AsJob -ArgumentList $MaxSec -ScriptBlock {
  param($maxSec)
  $sw = [Diagnostics.Stopwatch]::StartNew()
  $names = @('LogonUI', 'explorer', 'shutdown', 'smartscreen', 'consent', 'winlogon', 'sihost', 'notepad', 'msedgewebview2', 'powershell', 'wscript', 'conhost', 'taskhostw', 'ctfmon')
  $known = @{}; $user = -1; $empty = $false; $newLogon = -1.0
  function T { (Get-Date).ToString('HH:mm:ss.fff') }
  while ($sw.Elapsed.TotalSeconds -lt $maxSec) {
    $all = [Diagnostics.Process]::GetProcesses()
    $now = @{}; $inUser = 0
    foreach ($p in $all) {
      $n = $p.ProcessName
      if ($names -contains $n -or $n -like 'pecofence*' -or $n -like 'pf_*' -or $n -like 'ua-*' -or $n -like 'dp-*' -or $n -like 'sd-*') { $now["$n|$($p.Id)|session $($p.SessionId)"] = 1 }
      if ($user -lt 0 -and $n -eq 'explorer') { $user = $p.SessionId; "$(T) the user's session is $user" }
      if ($p.SessionId -eq $user) { $inUser++ }
    }
    foreach ($p in $all) { $p.Dispose() }
    foreach ($k in $now.Keys) { if (-not $known.ContainsKey($k)) { $known[$k] = 1; "$(T) + $k" } }
    foreach ($k in @($known.Keys)) { if (-not $now.ContainsKey($k)) { $known.Remove($k); "$(T) - $k" } }
    if ($user -ge 0 -and -not $empty -and $inUser -eq 0) { $empty = $true; "$(T) the user's session $user has no process left" }
    if ($empty -and $newLogon -lt 0 -and @($now.Keys | Where-Object { $_ -like 'LogonUI|*' -and $_ -notlike "*|session $user" }).Count) { $newLogon = $sw.Elapsed.TotalSeconds; "$(T) LogonUI of another session is there: the sign-in screen" }
    if ($newLogon -ge 0 -and $sw.Elapsed.TotalSeconds - $newLogon -gt 3) { break }
    Start-Sleep -Milliseconds 30
  }
  "$(T) watch ends after $([int]$sw.Elapsed.TotalSeconds) s"
}
# A picture of the guest's screen every second while the watch runs.
$vmms = Get-CimInstance -Namespace root\virtualization\v2 -ClassName Msvm_VirtualSystemManagementService
$cs = Get-CimInstance -Namespace root\virtualization\v2 -ClassName Msvm_ComputerSystem -Filter "ElementName='$VM'"
$vssd = Get-CimAssociatedInstance -InputObject $cs -ResultClassName Msvm_VirtualSystemSettingData | Where-Object { $_.VirtualSystemType -eq 'Microsoft:Hyper-V:System:Realized' }
$w = 800; $h = 450; $shots = 0
while ($job.State -eq 'Running') {
  try {
    $r = Invoke-CimMethod -InputObject $vmms -MethodName GetVirtualSystemThumbnailImage -Arguments @{ TargetSystem = $vssd; WidthPixels = [uint16]$w; HeightPixels = [uint16]$h } -ErrorAction Stop
    if ($r.ImageData -and $r.ImageData.Length -ge $w * $h * 2) {
      $bmp = New-Object Drawing.Bitmap($w, $h, [Drawing.Imaging.PixelFormat]::Format16bppRgb565)
      $bd = $bmp.LockBits((New-Object Drawing.Rectangle(0, 0, $w, $h)), [Drawing.Imaging.ImageLockMode]::WriteOnly, [Drawing.Imaging.PixelFormat]::Format16bppRgb565)
      [Runtime.InteropServices.Marshal]::Copy([byte[]]$r.ImageData, 0, $bd.Scan0, $w * $h * 2)
      $bmp.UnlockBits($bd)
      $bmp.Save((Join-Path $dir ("s-{0}.png" -f (Get-Date -Format 'HHmmss-fff'))), [Drawing.Imaging.ImageFormat]::Png)
      $bmp.Dispose(); $shots++
    }
  } catch { }
  Receive-Job $job -ErrorAction SilentlyContinue | ForEach-Object { "$_" }
  Start-Sleep -Milliseconds 700
}
Receive-Job $job -ErrorAction SilentlyContinue | ForEach-Object { "$_" }
if ($job.State -eq 'Failed') { Say "the watch's job failed: $($job.ChildJobs[0].JobStateInfo.Reason.Message)" }
Say "job state $($job.State); pictures $shots in $dir; host clock minus guest clock is not measured: all times above the first line are the guest's"
Remove-Job $job -Force -ErrorAction SilentlyContinue
Remove-PSSession $s -ErrorAction SilentlyContinue