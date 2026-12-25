# Installs every software update Windows Update offers and writes what it did to C:\pf\patch.log.
# box.sh patch runs it as SYSTEM from the task PFPatch: Windows' installer refuses an ssh session.
$log = 'C:\pf\patch.log'
Set-Content $log "start $(Get-Date -Format s)"
$found = -1; $reboot = $false
try {
  $session = New-Object -ComObject Microsoft.Update.Session
  $result = $session.CreateUpdateSearcher().Search("IsInstalled=0 and Type='Software' and IsHidden=0")
  $updates = New-Object -ComObject Microsoft.Update.UpdateColl
  foreach ($u in $result.Updates) { Add-Content $log "  $($u.Title)"; [void]$updates.Add($u) }
  $found = $updates.Count
  if ($found -gt 0) {
    $down = $session.CreateUpdateDownloader(); $down.Updates = $updates; [void]$down.Download()
    $inst = $session.CreateUpdateInstaller(); $inst.Updates = $updates; $r = $inst.Install()
    Add-Content $log ('installed: result {0} (2 is success), 0x{1:x8}' -f $r.ResultCode, $r.HResult)
    $reboot = $r.RebootRequired
  }
} catch { Add-Content $log "error: $_" }
$v = Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion'
Add-Content $log "done: found $found, reboot $reboot, build $($v.CurrentBuild).$($v.UBR)"
