# What box.sh up does as Administrator once per start of a test box, before its first job, so that
# Windows' own updates do not land in the middle of a run. One line of output for each part that did
# something.
#
# 1. Edge's updater and Windows' automatic update are switched off, so the box keeps the versions of
#    its image for the whole run: the updater's two scheduled tasks and its two services are disabled,
#    and policies give Windows Update no server to ask and say no automatic update (the Store's apps
#    too). Measured on three boxes just launched from the image (2026-12-08): the updater replaced
#    Edge 4 to 7 minutes and the WebView2 runtime about 7 minutes after boot; Windows Update installed
#    components after 5 to 6 and 15.5 minutes and started its service again after `up` had stopped
#    it; Windows' servicing ran after 10.5 minutes, and a browser start took 4.2 s then (0.3 s is
#    usual). Only on an EC2 box: a guest or a PC is its owner's. $PfUpdates = 'on' (WINTEST_UPDATES=on) leaves them as Windows has them, and puts
#    them back on a box whose image or earlier `up` had them off: the release test's install pass runs
#    like that, since a person's PC updates itself. An installer the updater is running already is let
#    finish first (6 minutes at most): ended halfway it leaves Edge or the runtime in pieces.
#    The image must be made again on purpose for a current WebView2 runtime: README.md, "The boxes".
#    With them goes Defender's "block at first sight": the first run of a program file Defender's cloud
#    has not seen waits for the cloud's answer, up to 10 s, under Windows Security's notice "Security
#    scan required", which stands over the corner of the screen. Every new build's four programs are
#    such files on every box: the notice covered the window under test in four jobs on 2026-12-07.
#    Off on a test box, on again with WINTEST_UPDATES=on.
#
# 2. Windows Defender takes new security intelligence about 11.5 minutes after a box starts, and the
#    first process made from each program file after that waits 0.4 to 2.1 s for Defender's look at
#    the file (2026-12-08, 13 boxes: every other process is made in 1 ms). A check that gives a
#    process start under 2 s failed from it once in 31 runs (watchdog-dump, job m24: 2,035 ms). The
#    update is taken now and waited for, so that no job meets it.
#
# 3. Windows' Automatic Maintenance is switched off with the updates (MaintenanceDisabled = 1 under
#    Schedule\Maintenance). On a box fresh from the image it starts some twenty tasks in one second
#    14 minutes after the sign-in and again after 26 to 33 minutes; one of them (RegIdleBackup)
#    holds a registry hive about 0.7 s, and every key open of another program waits behind it,
#    while the disk is busy with the others (found 2026-12-11 with a probe and a wait trace). A
#    job's last check, the UI thread's answer within 300 ms, failed from it at exactly those ages:
#    two lines of 502 in the whole suite of 2026-12-16 (371 ms inside NtOpenKeyEx at 26.0 minutes,
#    891 ms at a start of the program at 14.0 minutes). A PC runs its maintenance while its
#    person is away; a box has no such hour. WINTEST_UPDATES=on takes the value out again.
$ErrorActionPreference = 'SilentlyContinue'
if (-not $PfUpdates) { $PfUpdates = 'off' }
$boot = (Get-CimInstance Win32_OperatingSystem).LastBootUpTime.ToString('o')
New-Item -ItemType Directory -Force C:\pf | Out-Null

$onEc2 = (Get-CimInstance Win32_ComputerSystem).Manufacturer -eq 'Amazon EC2'
$off = $PfUpdates -ne 'on'
$mark = 'C:\pf\updates.txt'
$todo = $onEc2 -and (Get-Content $mark -TotalCount 1) -ne "$boot $PfUpdates"
$wu = 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate'; $store = 'HKLM:\SOFTWARE\Policies\Microsoft\WindowsStore'
$maint = 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Schedule\Maintenance'
$waited = 0
if ($todo) {
  # Edge's updater first: it starts two minutes after boot.
  $t = Get-Date
  if ($off) {
    while (((Get-Date) - $t).TotalSeconds -lt 360 -and (Get-CimInstance Win32_Process | Where-Object { $_.ExecutablePath -like '*\Microsoft\EdgeUpdate\Install\*' -or ($_.Name -eq 'setup.exe' -and $_.ExecutablePath -like '*\Microsoft\Edge*') })) { Start-Sleep -Seconds 2 }
    $waited = [int]((Get-Date) - $t).TotalSeconds
    Get-ScheduledTask -TaskName 'MicrosoftEdgeUpdateTask*' | Disable-ScheduledTask | Out-Null
    foreach ($s in 'edgeupdate', 'edgeupdatem') { Stop-Service $s -Force; Set-Service $s -StartupType Disabled }
    Get-Process MicrosoftEdgeUpdate | Stop-Process -Force
    Set-MpPreference -DisableBlockAtFirstSeen $true
    if (-not (Test-Path $maint)) { New-Item $maint | Out-Null }
    Set-ItemProperty $maint MaintenanceDisabled 1 -Type DWord
  } else {
    Set-MpPreference -DisableBlockAtFirstSeen $false
    Remove-ItemProperty $maint MaintenanceDisabled
    Get-ScheduledTask -TaskName 'MicrosoftEdgeUpdateTask*' | Enable-ScheduledTask | Out-Null
    & sc.exe config edgeupdate start= delayed-auto | Out-Null; Set-Service edgeupdatem -StartupType Manual
    Remove-ItemProperty "$wu\AU" UseWUServer, NoAutoUpdate; Remove-ItemProperty $wu WUServer, WUStatusServer, DoNotConnectToWindowsUpdateInternetLocations; Remove-ItemProperty $store AutoDownload
  }
}

$dmark = 'C:\pf\defender-update.txt'
if ((Get-Content $dmark -TotalCount 1) -ne $boot) {
  $t = Get-Date; $before = (Get-MpComputerStatus).AntivirusSignatureVersion
  # Asked again while it fails: MpCmdRun gives up at once (exit 2; 0x80070652, an installation already
  # running, in %TEMP%\MpCmdRun.log) while an update that Defender started by itself is running. Defender
  # starts one in the first minute of a box once the image's intelligence is seven days old (it calls it
  # out of date then): for the image of 2026-12-01 from 2026-12-07 23:09 UTC on, on all ten boxes
  # launched after that and on none of the 13 before. Asked once, this step printed "exit 2" after 1 s,
  # the policies below then stopped Windows Update under the running update (Defender's event 2001,
  # 0x8024001e), and Defender took the update 4.5 minutes after boot, where the jobs are. Asked every
  # 5 s, the step is through after 34 to 50 s.
  # -MMPC: straight from Microsoft's server. Without it MpCmdRun asks Windows Update first, which the
  # policies below refuse at every later start of a box (0x8024500c, exit 2; taking the policies out just
  # before did not help), and it goes on to Microsoft's server by itself with no intelligence at all,
  # not with the current one.
  $tries = 0
  do {
    if ($tries) { Start-Sleep -Seconds 5 }
    $tries++
    & "$env:ProgramFiles\Windows Defender\MpCmdRun.exe" -SignatureUpdate -MMPC | Out-Null
    $code = $LASTEXITCODE
  } while ($code -ne 0 -and ((Get-Date) - $t).TotalSeconds -lt 180)
  $after = (Get-MpComputerStatus).AntivirusSignatureVersion
  $seen = $null
  if ($after -ne $before) {
    # Through: Defender's own event of the new version, and its settings event a second after it.
    for ($i = 0; $i -lt 60 -and -not $seen; $i++) {
      $seen = Get-WinEvent -FilterHashtable @{ LogName = 'Microsoft-Windows-Windows Defender/Operational'; Id = 2000; StartTime = $t } -MaxEvents 1
      if (-not $seen) { Start-Sleep -Seconds 1 }
    }
    Start-Sleep -Seconds 3
  }
  Set-Content $dmark $boot
  "defender: security intelligence $before -> $after in $([int]((Get-Date) - $t).TotalSeconds) s, MpCmdRun exit $code$(if ($tries -gt 1) { " at try $tries" })$(if ($after -ne $before -and -not $seen) { ', its event 2000 not seen' })"
}

if ($todo) {
  if ($off) {
    # Windows Update finds no server from here on (its scan comes 4.5 minutes after boot): the policy for an
    # update server of one's own, pointed at this box, and no other source. "No automatic update" alone did
    # not hold it: four components were installed 5 minutes after boot with that policy set.
    New-Item -Force "$wu\AU" | Out-Null; New-Item -Force $store | Out-Null
    Set-ItemProperty $wu WUServer 'http://127.0.0.1:9'; Set-ItemProperty $wu WUStatusServer 'http://127.0.0.1:9'
    Set-ItemProperty $wu DoNotConnectToWindowsUpdateInternetLocations 1 -Type DWord
    Set-ItemProperty "$wu\AU" UseWUServer 1 -Type DWord; Set-ItemProperty "$wu\AU" NoAutoUpdate 1 -Type DWord
    Set-ItemProperty $store AutoDownload 2 -Type DWord
    Stop-Service UsoSvc -Force; Stop-Service wuauserv -Force
  } else {
    Start-Service UsoSvc
  }
  $webview = (Get-Item 'C:\Program Files (x86)\Microsoft\EdgeWebView\Application\*\msedgewebview2.exe' | Sort-Object LastWriteTime | Select-Object -Last 1).VersionInfo.FileVersion
  $state = "Edge's updater: tasks $((@(Get-ScheduledTask -TaskName 'MicrosoftEdgeUpdateTask*') | ForEach-Object { $_.State }) -join ', '), services $((Get-Service edgeupdate, edgeupdatem | ForEach-Object { $_.StartType }) -join ', '); Windows Update: server '$((Get-ItemProperty $wu).WUServer)', no automatic update '$((Get-ItemProperty "$wu\AU").NoAutoUpdate)'; Defender's block at first sight $(if ((Get-MpPreference).DisableBlockAtFirstSeen) { 'off' } else { 'on' }); Automatic Maintenance $(if ((Get-ItemProperty $maint).MaintenanceDisabled -eq 1) { 'off' } else { 'on' })"
  Set-Content $mark "$boot $PfUpdates"
  "updates: $(if ($off) { 'off' } else { 'as Windows has them' }) ($state); WebView2 runtime $webview$(if ($waited -ge 2) { "; waited $waited s for an installer of the updater" })"
}
exit 0
