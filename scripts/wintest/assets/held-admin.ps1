# The Administrator's part of tests/first-text-held.ps1, started beside the job by tests/first-text-held.sh:
# when the job asks (C:\pf\run\want-hold.txt), GDI's font fallback data file (HKLM ... LanguagePack\DataStore_V1.0
# DataFilePath, C:\Windows\Fonts\staticcache.dat) is pointed at a fresh copy whose next open is held HoldMs
# (hold-open.ps1), and pointed back when the hold is over. The states are in C:\pf\run\hold.txt.
param([int]$HoldMs = 2000, [int]$WaitSec = 240)
# What this helper did, for the one who reads a failed run: C:\pf\held-admin.log.
function Note([string]$s) { [IO.File]::AppendAllText('C:\pf\held-admin.log', "$((Get-Date).ToUniversalTime().ToString('HH:mm:ss.fff')) $s`r`n") }
Note "started, hold $HoldMs ms, waits $WaitSec s for the job's word"
$key = 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\LanguagePack\DataStore_V1.0'
$real = 'C:\Windows\Fonts\staticcache.dat'
# A word left by an earlier job is not this job's.
Remove-Item C:\pf\run\want-hold.txt, C:\pf\run\hold.txt -ErrorAction SilentlyContinue
$end = (Get-Date).AddSeconds($WaitSec)
while (-not (Test-Path C:\pf\run\want-hold.txt) -and (Get-Date) -lt $end) { Start-Sleep -Milliseconds 50 }
if (-not (Test-Path C:\pf\run\want-hold.txt)) { Note 'no job asked'; 'no job asked'; exit 1 }
Note 'the job asked'
New-Item -ItemType Directory -Force C:\pf\held | Out-Null
icacls C:\pf\held /grant 'pf:(OI)(CI)RX' | Out-Null
$copy = "C:\pf\held\sc-$((Get-Date).ToString('HHmmssfff')).dat"
Copy-Item $real $copy -Force
Set-ItemProperty $key DataFilePath $copy
Note "data file path set to $copy"
try { & C:\pf\kit\assets\hold-open.ps1 -Path $copy -HoldMs $HoldMs -WaitSec 60 -Out C:\pf\run\hold.txt }
finally { Set-ItemProperty $key DataFilePath $real; Note 'data file path set back' }
"data file path is $((Get-ItemProperty $key).DataFilePath) again"
