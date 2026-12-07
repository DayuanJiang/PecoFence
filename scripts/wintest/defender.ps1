# Windows Defender takes new security intelligence about 11.5 minutes after a box starts, and the
# first process made from each program file after that waits 0.4 to 2.1 s for Defender's look at
# the file (2026-12-08, 13 boxes: every other process is made in 1 ms). A check that gives a
# process start under 2 s failed from it once in 31 runs (watchdog-dump, job m24: 2,035 ms).
# box.sh up runs this as Administrator, once per start of the box: the update is taken now and
# waited for, so that no job meets it. One line of output; none when this start had its update.
$ErrorActionPreference = 'SilentlyContinue'
$boot = (Get-CimInstance Win32_OperatingSystem).LastBootUpTime.ToString('o')
$mark = 'C:\pf\defender-update.txt'
if ((Get-Content $mark -TotalCount 1) -eq $boot) { exit 0 }
$t = Get-Date; $before = (Get-MpComputerStatus).AntivirusSignatureVersion
& "$env:ProgramFiles\Windows Defender\MpCmdRun.exe" -SignatureUpdate | Out-Null
$code = $LASTEXITCODE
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
New-Item -ItemType Directory -Force C:\pf | Out-Null
Set-Content $mark $boot
"defender: security intelligence $before -> $after in $([int]((Get-Date) - $t).TotalSeconds) s, MpCmdRun exit $code$(if ($after -ne $before -and -not $seen) { ', its event 2000 not seen' })"
exit 0
