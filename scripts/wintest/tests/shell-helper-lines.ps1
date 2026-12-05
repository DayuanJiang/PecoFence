# The shell helper alone (pecofence-shell.exe, crates/shellhost): the lines it exchanges with PecoFence
# (crates/ipc/src/shell.rs), driven through its pipes without PecoFence.
#   R  menu mode: the first line is "ready" with the protocol version and the helper's process id; a request
#      gets the answer with its id; a line that is no request is skipped and logged; the helper ends at once
#      when its input closes
#   V  the single-shot mode reads its one line and ends with one of the exit codes
if (-not $Part) { $Part = 'RV' }
trap { PfTrap $_; continue }
$Helper = "$PfBin\pecofence-shell.exe"
$script:Pending = $null
function HelperStart([string]$arguments) {
  $psi = New-Object System.Diagnostics.ProcessStartInfo
  $psi.FileName = $Helper; $psi.Arguments = $arguments
  $psi.UseShellExecute = $false; $psi.CreateNoWindow = $true
  $psi.RedirectStandardInput = $true; $psi.RedirectStandardOutput = $true
  $psi.StandardOutputEncoding = [Text.Encoding]::UTF8
  $script:Pending = $null
  return [System.Diagnostics.Process]::Start($psi)
}
# Writes one line as UTF-8 (the stream's own writer would use the console's code page).
function HelperSend($p, [string]$line) {
  $bytes = [Text.Encoding]::UTF8.GetBytes($line + "`n")
  $p.StandardInput.BaseStream.Write($bytes, 0, $bytes.Length); $p.StandardInput.BaseStream.Flush()
}
# The helper's next line as an object, or $null when none came within $ms.
function HelperLine($p, [int]$ms = 5000) {
  if (-not $script:Pending) { $script:Pending = $p.StandardOutput.ReadLineAsync() }
  if (-not $script:Pending.Wait($ms)) { return $null }
  $text = $script:Pending.Result; $script:Pending = $null
  if ($null -eq $text) { return $null }
  try { return ($text | ConvertFrom-Json) } catch { return [pscustomobject]@{ line = 'unreadable'; text = $text } }
}
# The next line that is not a log line.
function HelperAnswer($p, [int]$ms = 5000) {
  for ($i = 0; $i -lt 200; $i++) { $l = HelperLine $p $ms; if (-not $l -or $l.line -ne 'log') { return $l } }
  return $null
}

Case 'setup'
Check 'the helper is part of the build' (Test-Path $Helper) "$Helper"
$file = DeskFile 'sh a.txt'

if ($Part -match 'R') {
  Case 'R menu mode'
  $p = HelperStart "--menu --dumps `"$PfRun`""
  $ready = HelperLine $p
  Check 'R the first line is ready, with the protocol version and the process id' ($ready -and $ready.line -eq 'ready' -and $ready.version -eq 1 -and $ready.pid -eq $p.Id) "$($ready | ConvertTo-Json -Compress)"
  HelperSend $p ('{"request":"build","id":7,"paths":[' + ($file | ConvertTo-Json) + '],"extended":false,"first":4096,"last":28671}')
  $a = HelperAnswer $p
  Check 'R a build request gets the answer with its id' ($a -and $a.id -eq 7 -and $a.line -in 'built', 'failed') "$(($a | ConvertTo-Json -Compress -Depth 4) -replace '"bgra":"[^"]{40,}"', '"bgra":"..."')"
  HelperSend $p 'hello, this is no request'
  $l = HelperLine $p
  Check 'R a line that is no request is logged and skipped' ($l -and $l.line -eq 'log' -and $l.level -eq 'warn' -and -not $p.HasExited) "$($l | ConvertTo-Json -Compress)"
  HelperSend $p '{"request":"expand","id":8,"menu":999,"sub":1}'
  $a = HelperAnswer $p
  Check 'R a request for a menu that is not the last one built fails with its id' ($a -and $a.id -eq 8 -and $a.line -eq 'failed') "$($a | ConvertTo-Json -Compress)"
  $t0 = Get-Date
  $p.StandardInput.Close()
  $gone = $p.WaitForExit(3000)
  Check 'R the helper ends at once when its input closes' ($gone -and ((Get-Date) - $t0).TotalMilliseconds -lt 1500) "ended: $gone after $([int]((Get-Date) - $t0).TotalMilliseconds) ms, exit code $(if ($gone) { $p.ExitCode })"
  if (-not $gone) { Stop-Process -Id $p.Id -Force }
}

if ($Part -match 'V') {
  Case 'V the single-shot mode'
  $p = HelperStart "--verb properties --dumps `"$PfRun`""
  HelperSend $p ('{"paths":[' + ($file | ConvertTo-Json) + '],"x":400,"y":300}')
  Start-Sleep -Seconds 3
  # A property sheet it opened is closed again.
  $sheet = @([W]::Tops('#32770') | Where-Object { [W]::ProcOf($_) -eq 'pecofence-shell' })
  foreach ($w in $sheet) { [W]::PostMessageW($w, 0x10, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null }
  $gone = $p.WaitForExit(12000)
  Check 'V it reads its line and ends by itself with one of the exit codes' ($gone -and $p.ExitCode -in 0, 1, 2, 3) "ended: $gone, exit code $(if ($gone) { $p.ExitCode }), property sheets it had open: $($sheet.Count)"
  if (-not $gone) { Stop-Process -Id $p.Id -Force }
}

Case 'cleanup'
Remove-Item -LiteralPath $file -Force -ErrorAction SilentlyContinue
Check 'no helper is left' (-not (Get-Process pecofence-shell -ErrorAction SilentlyContinue)) ''
