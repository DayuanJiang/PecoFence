# scripts/wintest/hyperv/guest-run.ps1 -VM <name> -Steps a+b+c -Base <folder>: runs the kit's steps
# files in a Hyper-V guest of the Windows PC, the way run.sh does on an EC2 box. Host side (an
# administrator; run-hyperv.sh starts it). Files come from <Base>\<Stage> (kit, bin, extra).
# Takes a checkpoint first and restores it at the end (with the video settings), so the guest is
# left as found. Guest account pf / pecofence with auto-logon and the PFJob task (see README).
# Results: <Base>\res-<VM><Tag>\<step>.tar (C:\pf\run of each job) and jobs.txt; progress in
# run-<VM><Tag>.log; done-<VM><Tag>.txt when it ends.
# Between steps files, -Steps takes: @restart (the guest shut down and started again, a cold boot
# with pf's auto-logon: the job after it is started by pf's sign-in itself, a logon trigger of the
# PFJob task, as a program that starts with Windows is; PowerShell Direct answers only half a
# minute later) and @signin (pf's password typed at the sign-in screen through Hyper-V's keyboard,
# after steps that ended with a sign-out, "shutdown /l"). -Scale 150 sets pf's desktop scale before
# the first job.
# -Uac presses Esc at every UAC prompt the steps announce, as "uac.sh answer <box> Escape" does on
# an EC2 box: the prompt is on the secure desktop, where only Hyper-V's keyboard reaches it.
param([string]$VM, [string]$Steps, [int]$Timeout = 1500, [int]$Width = 1600, [int]$Height = 900, [string]$Base = (Join-Path $env:TEMP 'pfwintest'), [string]$Stage = 'stage', [string]$Tag = '', [switch]$ClassicNotepad, [switch]$Elevated, [switch]$AdminPrep, [int]$Scale = 100, [switch]$Uac)
$ErrorActionPreference = 'Continue'
$base = $Base
$res = Join-Path $base "res-$VM$Tag"
$log = Join-Path $base "run-$VM$Tag.log"
$doneFile = Join-Path $base "done-$VM$Tag.txt"
Remove-Item $doneFile -ErrorAction SilentlyContinue
Remove-Item -Recurse -Force $res -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $res | Out-Null
function L($m) { "$(Get-Date -Format HH:mm:ss) $m" | Add-Content $log -Encoding UTF8 }
$cred = New-Object PSCredential('pf', (ConvertTo-SecureString 'pecofence' -AsPlainText -Force))
$cp = 'wintest-run'
$took = $false
$s = $null
$vid = $null

function Connect($tries = 60) {
  for ($i = 0; $i -lt $tries; $i++) {
    try { return (New-PSSession -VMName $VM -Credential $cred -ErrorAction Stop) } catch { Start-Sleep -Seconds 4 }
  }
  return $null
}
# Runs a block in the guest; reconnects once when the session broke.
function G([scriptblock]$b, $a = @()) {
  try { return (Invoke-Command -Session $script:s -ScriptBlock $b -ArgumentList $a -ErrorAction Stop) }
  catch {
    L "guest call failed: $($_.Exception.Message); reconnecting"
    if ($script:s) { Remove-PSSession $script:s -ErrorAction SilentlyContinue }
    $script:s = Connect
    if (-not $script:s) { throw 'no PowerShell Direct session after reconnect' }
    return (Invoke-Command -Session $script:s -ScriptBlock $b -ArgumentList $a)
  }
}

# pf's password expires 42 days after it was set (Windows' default age limit), and the guest then
# stops at the sign-in screen: no auto-logon, no PowerShell Direct ("invalid credentials"). The
# limit is taken off inside the checkpoint: Copy-VMFile needs no account (the guest's service
# writes as SYSTEM), so it puts a start-up script of the local Group Policy there, which runs at
# the next start; the files go again and one more start brings the auto-logon back. About a minute;
# the checkpoint restore undoes it, the guest's disk stays as it was.
function Unexpire() {
  L "no PowerShell Direct session: taking the age limit off pf's password (a start-up script put there by Copy-VMFile)"
  $d = Join-Path $base "unexpire-$VM$Tag"
  New-Item -ItemType Directory -Force $d | Out-Null
  Set-Content (Join-Path $d 'unexpire.cmd') -Encoding ASCII -Value 'net accounts /maxpwage:unlimited > C:\pfboot\unexpire.log 2>&1'
  Set-Content (Join-Path $d 'gpt.ini') -Encoding ASCII -Value "[General]`r`ngPCMachineExtensionNames=[{42B5FAAE-6536-11D2-AE5A-0000F87571E3}{40B6664F-4972-11D1-A7CA-0000F87571E3}]`r`nVersion=1"
  Set-Content (Join-Path $d 'scripts.ini') -Encoding Unicode -Value "`r`n[Startup]`r`n0CmdLine=C:\pfboot\unexpire.cmd`r`n0Parameters="
  $gp = 'C:\Windows\System32\GroupPolicy'
  try {
    Copy-VMFile -VMName $VM -SourcePath (Join-Path $d 'unexpire.cmd') -DestinationPath 'C:\pfboot\unexpire.cmd' -FileSource Host -CreateFullPath -Force -ErrorAction Stop
    Copy-VMFile -VMName $VM -SourcePath (Join-Path $d 'scripts.ini') -DestinationPath "$gp\Machine\Scripts\scripts.ini" -FileSource Host -CreateFullPath -Force -ErrorAction Stop
    Copy-VMFile -VMName $VM -SourcePath (Join-Path $d 'gpt.ini') -DestinationPath "$gp\gpt.ini" -FileSource Host -CreateFullPath -Force -ErrorAction Stop
  } catch { L "Copy-VMFile failed: $($_.Exception.Message)"; return }
  Stop-VM -Name $VM -Force; Start-VM -Name $VM
  $u = Connect 30
  if (-not $u) { L 'still no PowerShell Direct session after the start-up script'; return }
  $r = Invoke-Command -Session $u -ScriptBlock {
    param($gp)
    $key = 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Group Policy'
    Remove-Item -Force "$gp\gpt.ini", "$gp\Machine\Scripts\scripts.ini" -ErrorAction SilentlyContinue
    Remove-Item -Recurse -Force "$key\Scripts\Startup", "$key\State\Machine\Scripts\Startup" -ErrorAction SilentlyContinue
    $out = "$(Get-Content C:\pfboot\unexpire.log -ErrorAction SilentlyContinue)"
    Remove-Item -Recurse -Force C:\pfboot -ErrorAction SilentlyContinue
    $out
  } -ArgumentList $gp
  Remove-PSSession $u -ErrorAction SilentlyContinue
  L "net accounts /maxpwage:unlimited: $r"
  Stop-VM -Name $VM -Force; Start-VM -Name $VM
}

# pf's desktop: Explorer runs. The seconds it took, or -1.
function WaitDesktop($sec = 180) {
  $t = Get-Date
  while (((Get-Date) - $t).TotalSeconds -lt $sec) {
    $n = try { G { @(Get-Process explorer -ErrorAction SilentlyContinue).Count } } catch { 0 }
    if ($n -gt 0) { return [int]((Get-Date) - $t).TotalSeconds }
    Start-Sleep -Seconds 2
  }
  return -1
}
# A cold boot: the guest shuts down (Hyper-V's shutdown service) and starts again.
function ColdBoot() {
  if ($script:s) { Remove-PSSession $script:s -ErrorAction SilentlyContinue }
  Stop-VM -Name $VM -Force; Start-VM -Name $VM
  $script:s = Connect
  if (-not $script:s) { throw 'no PowerShell Direct session after the restart' }
  return (WaitDesktop)
}
function HvKey([int]$code) {
  $id = (Get-VM -Name $VM).Id.ToString()
  $kb = Get-CimInstance -Namespace root\virtualization\v2 -ClassName Msvm_Keyboard | Where-Object { $_.SystemName -eq $id }
  Invoke-CimMethod -InputObject $kb -MethodName TypeKey -Arguments @{ keyCode = [uint32]$code } | Out-Null
}
# The steps announce a UAC prompt with a file in C:\pf\run: uac-wait-* (Esc 4 s later), uac-now-*
# (Esc at once), uac-end-* (consent.exe is ended: a prompt that waits minimized takes no key).
$uacSeen = @()
function UacAnswer() {
  $now = @(G { Get-ChildItem C:\pf\run\uac-wait-*.txt, C:\pf\run\uac-now-*.txt, C:\pf\run\uac-end-*.txt -Name -ErrorAction SilentlyContinue })
  $script:uacSeen = @($script:uacSeen | Where-Object { $now -contains $_ })
  foreach ($f in $now) {
    if ($script:uacSeen -contains $f) { continue }
    $script:uacSeen += $f
    if ($f -like 'uac-end-*') { G { Stop-Process -Name consent -Force -ErrorAction SilentlyContinue } | Out-Null; L "$($f): consent.exe ended"; continue }
    if ($f -like 'uac-wait-*') { Start-Sleep -Seconds 4 }
    HvKey 27
    L "$($f): Esc"
  }
}
# pf's password typed at the sign-in screen, as a person does after a sign-out.
function SignIn() {
  $id = (Get-VM -Name $VM).Id.ToString()
  $kb = Get-CimInstance -Namespace root\virtualization\v2 -ClassName Msvm_Keyboard | Where-Object { $_.SystemName -eq $id }
  for ($i = 0; $i -lt 30 -and (G { @(Get-Process explorer -ErrorAction SilentlyContinue).Count }) -gt 0; $i++) { Start-Sleep -Seconds 1 }
  Start-Sleep -Seconds 4
  for ($try = 0; $try -lt 3; $try++) {
    # Any key brings the password box; Esc types nothing into it.
    Invoke-CimMethod -InputObject $kb -MethodName TypeKey -Arguments @{ keyCode = [uint32]27 } | Out-Null
    Start-Sleep -Seconds 2
    Invoke-CimMethod -InputObject $kb -MethodName TypeText -Arguments @{ asciiText = 'pecofence' } | Out-Null
    Start-Sleep -Milliseconds 500
    Invoke-CimMethod -InputObject $kb -MethodName TypeKey -Arguments @{ keyCode = [uint32]13 } | Out-Null
    $w = WaitDesktop 30
    if ($w -ge 0) { return $w }
  }
  return -1
}

try {
  $v = Get-VM -Name $VM -ErrorAction Stop
  $snaps = @(Get-VMSnapshot -VMName $VM -ErrorAction SilentlyContinue)
  if ($v.State -ne 'Off' -or $snaps.Count -gt 0) { throw "VM $VM is in use: state $($v.State), checkpoints $($snaps.Count)" }
  $vid = Get-VMVideo -VMName $VM
  L "video before: $($vid.ResolutionType) $($vid.HorizontalResolution)x$($vid.VerticalResolution)"
  Checkpoint-VM -Name $VM -SnapshotName $cp -ErrorAction Stop
  $took = $true
  L "checkpoint $cp taken"
  try { Set-VMVideo -VMName $VM -ResolutionType Single -HorizontalResolution $Width -VerticalResolution $Height -ErrorAction Stop; L "video set to ${Width}x${Height}" }
  catch { L "Set-VMVideo failed: $($_.Exception.Message)" }
  Start-VM -Name $VM -ErrorAction Stop
  $t0 = Get-Date
  $s = Connect 12
  if (-not $s) { Unexpire; $s = Connect }
  if (-not $s) { throw 'no PowerShell Direct session' }
  WaitDesktop | Out-Null
  L "guest desktop up after $([int]((Get-Date) - $t0).TotalSeconds) s"
  Start-Sleep -Seconds 20

  $prep = G {
    New-Item -ItemType Directory -Force C:\pf | Out-Null
    Remove-Item -Recurse -Force C:\pf\kit, C:\pf\bin, C:\pf\extra, C:\pf\run, C:\pf\run.tar -ErrorAction SilentlyContinue
    # The job runs hidden (no console window on the desktop), at normal priority, as on the EC2 boxes.
    Set-Content -Path C:\pf\run-job.vbs -Encoding ASCII -Value 'CreateObject("WScript.Shell").Run "powershell.exe -NoProfile -ExecutionPolicy Bypass -File C:\pf\job.ps1", 0, True'
    $st = (Get-ScheduledTask PFJob).Settings
    $st.Priority = 4
    $st.ExecutionTimeLimit = 'PT3H'
    Set-ScheduledTask -TaskName PFJob -Action (New-ScheduledTaskAction -Execute 'wscript.exe' -Argument 'C:\pf\run-job.vbs') -Settings $st | Out-Null
    # Spotlight off, so the wallpaper stays the same.
    New-Item -Force 'HKCU:\Software\Microsoft\Windows\CurrentVersion\DesktopSpotlight\Settings' | Out-Null
    Set-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\DesktopSpotlight\Settings' EnabledState 0 -Type DWord
    New-Item -Force 'HKCU:\Software\Policies\Microsoft\Windows\CloudContent' | Out-Null
    Set-ItemProperty 'HKCU:\Software\Policies\Microsoft\Windows\CloudContent' DisableSpotlightCollectionOnDesktop 1 -Type DWord
    Set-ItemProperty 'HKCU:\Software\Policies\Microsoft\Windows\CloudContent' DisableWindowsSpotlightFeatures 1 -Type DWord
    # Windows Security's notices off for pf: a guest that was restored from a checkpoint has old virus
    # definitions and says so ("Update virus protection") over the corner where the steps read
    # PecoFence's notices; its window also takes the foreground and closes the taskbar's flyout of
    # hidden icons before a click on PecoFence's icon lands.
    # The same for OneDrive, which is ended as well: its "Turn On Windows Backup" notice comes a few
    # minutes after a start, into the same corner.
    Get-Process OneDrive -ErrorAction SilentlyContinue | Stop-Process -Force
    Remove-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' OneDrive -ErrorAction SilentlyContinue
    foreach ($app in 'Windows.SystemToast.SecurityAndMaintenance', 'Windows.Defender.SecurityCenter', 'Microsoft.SkyDrive.Desktop') {
      $nk = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Notifications\Settings\$app"
      New-Item -Force $nk | Out-Null
      Set-ItemProperty $nk Enabled 0 -Type DWord
    }
    $t = Get-ScheduledTask PFJob
    "action=$($t.Actions[0].Execute) $($t.Actions[0].Arguments) priority=$($t.Settings.Priority) user=$($t.Principal.UserId) $($t.Principal.LogonType) $($t.Principal.RunLevel)"
  }
  L "prep: $prep"
  if ($Elevated) {
    # The jobs (the app, its CLI and the steps) run with pf's full administrator token, as for a
    # user who starts PecoFence as administrator; the checkpoint restore undoes it.
    $el = G { $p = (Get-ScheduledTask PFJob).Principal; $p.RunLevel = 'Highest'; Set-ScheduledTask -TaskName PFJob -Principal $p | Out-Null; 'PFJob run level ' + (Get-ScheduledTask PFJob).Principal.RunLevel }
    L $el
  }
  if ($ClassicNotepad) {
    # The kit's steps expect the classic Notepad (as on Server 2025): the Store Notepad restores
    # the tabs of earlier jobs and shows "Cannot find ..." boxes over them.
    $np = G { Get-AppxPackage *WindowsNotepad* | Remove-AppxPackage -ErrorAction Continue 2>&1 | Out-String; 'left: ' + @(Get-AppxPackage *WindowsNotepad*).Count }
    L "store notepad removed: $np"
  }
  foreach ($d in 'kit', 'bin', 'extra') { Copy-Item -ToSession $s -Path (Join-Path $base "$Stage\$d") -Destination 'C:\pf\' -Recurse -Force }
  L ('copied: ' + (G { (Get-ChildItem -Recurse -File C:\pf\kit, C:\pf\bin, C:\pf\extra | Measure-Object).Count }) + ' files')
  # What steps need an administrator for (a driver, a machine setting): --extra's prepare-guest.ps1
  # runs once in the guest before the jobs; the checkpoint restore takes it away again.
  $pre = G { if (Test-Path C:\pf\extra\prepare-guest.ps1) { & powershell.exe -NoProfile -ExecutionPolicy Bypass -File C:\pf\extra\prepare-guest.ps1 2>&1 | Out-String } }
  if ($pre) { L "prepare-guest: $pre" }
  if ($AdminPrep) {
    # run-hyperv.sh --prep: the file runs here as administrator, before the first job.
    $po = try { Invoke-Command -Session $s -FilePath (Join-Path $base "$Stage\prep.ps1") -ErrorAction Stop 2>&1 | Out-String } catch { "failed: $($_.Exception.Message)" }
    L "prep script: $($po.Trim())"
  }
  if ($Scale -ne 100) {
    # The scale of pf's desktop is read at sign-in: set, then a restart.
    G { param($dpi) Set-ItemProperty 'HKCU:\Control Panel\Desktop' LogPixels $dpi -Type DWord; Set-ItemProperty 'HKCU:\Control Panel\Desktop' Win8DpiScaling 1 -Type DWord } @([int](96 * $Scale / 100)) | Out-Null
    $w = ColdBoot
    Start-Sleep -Seconds 15
    L "scale $Scale %: desktop after $w s, AppliedDPI $(G { (Get-ItemProperty 'HKCU:\Control Panel\Desktop\WindowMetrics').AppliedDPI })"
  }

  foreach ($name in $Steps.Split('+')) {
    L "== $name"
    if ($name -eq '@restart') { $atBoot = $true; continue }
    if ($name -eq '@signin') { L "signed in again: desktop after $(SignIn) s"; continue }
    # Steps that ended the session themselves (a restart, a sign-out): the next job needs pf's desktop.
    if ((WaitDesktop) -lt 0) { L 'no desktop of pf: the job cannot start' }
    $st = G {
      param($name, $atBoot)
      # The kit's own reset when it has one (newer kits also end Edge and left setup programs).
      if (Test-Path C:\pf\kit\ctl.ps1) { & powershell.exe -NoProfile -ExecutionPolicy Bypass -File C:\pf\kit\ctl.ps1 reset | Out-Null }
      # Task Manager too: pf is an administrator in the guests, so it runs elevated there and the steps
      # that started it (open-off-ui) cannot close it; left open it covers the next job's fences.
      Get-Process pecofence, pecofence-watchdog, pecofence-shell, pecofence-cli, notepad, msedge, Taskmgr -ErrorAction SilentlyContinue | Stop-Process -Force
      Start-Sleep -Milliseconds 500
      $lo = 'C:\Users\pf\AppData\Local'; $ro = 'C:\Users\pf\AppData\Roaming'
      Remove-Item -Recurse -Force C:\pf\run, C:\pf\run.tar, "$lo\PecoFence", "$ro\PecoFence", "$ro\OpenFence" -ErrorAction SilentlyContinue
      New-Item -ItemType Directory -Force C:\pf\run | Out-Null
      $j = "`$PfSteps = 'C:\pf\kit\steps\$name.ps1'`r`n. C:\pf\kit\job.ps1`r`n"
      [IO.File]::WriteAllText('C:\pf\job.ps1', $j, (New-Object Text.UTF8Encoding($true)))
      for ($i = 0; $i -lt 90 -and (Get-ScheduledTask PFJob).State -eq 'Running'; $i++) { Start-Sleep -Seconds 1 }
      if ((Get-ScheduledTask PFJob).State -eq 'Running') { return 'busy' }
      if ($atBoot) {
        Set-ScheduledTask -TaskName PFJob -Trigger (New-ScheduledTaskTrigger -AtLogOn -User "$env:COMPUTERNAME\pf") | Out-Null
        return 'at boot'
      }
      Start-ScheduledTask -TaskName PFJob
      for ($i = 0; $i -lt 40; $i++) {
        if ((Get-ScheduledTask PFJob).State -eq 'Running' -or (Test-Path C:\pf\run\done.txt)) { return 'started' }
        Start-Sleep -Milliseconds 250
      }
      return 'not started'
    } @($name, $atBoot)
    $t = Get-Date
    if ($st -eq 'at boot') {
      $atBoot = $false
      $w = ColdBoot
      $t = Get-Date
      # The trigger goes again: a later sign-in of the run starts no job by itself.
      $tr = G { $task = Get-ScheduledTask PFJob; $task.Triggers[0].Enabled = $false; Set-ScheduledTask -InputObject $task | Out-Null; "task $((Get-ScheduledTask PFJob).State), trigger enabled=$((Get-ScheduledTask PFJob).Triggers[0].Enabled), done file=$(Test-Path C:\pf\run\done.txt)" }
      L "cold boot: the job was started by pf's sign-in; PowerShell Direct and the desktop $w s later; $tr"
      $st = 'started'
    }
    $status = $st
    if ($st -eq 'started') {
      while ($true) {
        if ($Uac) { Start-Sleep -Seconds 2; UacAnswer } else { Start-Sleep -Seconds 5 }
        $status = G { $state = (Get-ScheduledTask PFJob).State; if (Test-Path C:\pf\run\done.txt) { 'done' } elseif ($state -eq 'Running') { 'running' } else { 'ended' } }
        if ($status -ne 'running') { break }
        if (((Get-Date) - $t).TotalSeconds -gt $Timeout) { G { Stop-ScheduledTask -TaskName PFJob } | Out-Null; $status = "timeout after ${Timeout}s"; break }
      }
    }
    $secs = [int]((Get-Date) - $t).TotalSeconds
    "$name $secs $status" | Add-Content (Join-Path $res 'jobs.txt') -Encoding ASCII
    L "$name $status in $secs s"
    $col = G {
      Get-Process pecofence, pecofence-watchdog, pecofence-shell, pecofence-cli, notepad -ErrorAction SilentlyContinue | Stop-Process -Force
      Start-Sleep -Milliseconds 500
      New-Item -ItemType Directory -Force C:\pf\run\logs, C:\pf\run\shots | Out-Null
      Copy-Item 'C:\Users\pf\AppData\Local\PecoFence\*.log' C:\pf\run\logs -ErrorAction SilentlyContinue
      $items = @(Get-ChildItem C:\pf\run -File | ForEach-Object { "run\$($_.Name)" }) + @('run\logs', 'run\shots')
      $err = & tar.exe -cf C:\pf\run.tar -C C:\pf @items 2>&1 | Out-String
      'collected ' + (Get-Item C:\pf\run.tar).Length + ' ' + $err.Trim()
    }
    L $col
    Copy-Item -FromSession $s -Path C:\pf\run.tar -Destination (Join-Path $res "$name.tar") -Force
  }
} catch {
  L "ERROR $($_.Exception.Message)"
} finally {
  if ($s) { Remove-PSSession $s -ErrorAction SilentlyContinue }
  if ($took) {
    Stop-VM -Name $VM -TurnOff -Force -ErrorAction SilentlyContinue
    Restore-VMSnapshot -VMName $VM -Name $cp -Confirm:$false -ErrorAction SilentlyContinue
    Remove-VMSnapshot -VMName $VM -Name $cp -ErrorAction SilentlyContinue
    $v2 = Get-VMVideo -VMName $VM
    if ($vid -and ($v2.ResolutionType -ne $vid.ResolutionType -or $v2.HorizontalResolution -ne $vid.HorizontalResolution -or $v2.VerticalResolution -ne $vid.VerticalResolution)) {
      Set-VMVideo -VMName $VM -ResolutionType $vid.ResolutionType -HorizontalResolution $vid.HorizontalResolution -VerticalResolution $vid.VerticalResolution
      $v2 = Get-VMVideo -VMName $VM
    }
    L "restored: state $((Get-VM $VM).State), checkpoints $(@(Get-VMSnapshot -VMName $VM).Count), video $($v2.ResolutionType) $($v2.HorizontalResolution)x$($v2.VerticalResolution)"
  }
  'done' | Set-Content $doneFile
}
