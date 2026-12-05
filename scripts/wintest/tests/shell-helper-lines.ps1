# The shell helper alone (pecofence-shell.exe, crates/shellhost): the lines it exchanges with PecoFence
# (crates/ipc/src/shell.rs), driven through its pipes without PecoFence.
#   R  menu mode: the first line is "ready" with the protocol version and the helper's process id; a request
#      gets the answer with its id; a line that is no request is skipped and logged; the helper ends at once
#      when its input closes
#   M  the menu of a text file: rows with the verbs open and properties, icons as pixels; 发送到 answers at once
#      and gets its rows by "changed"; an entry of an older menu does not run; "Copy as path" runs with the
#      helper's hidden window in front; a build right after it is built; "idle" follows; "retire" ends an idle helper
#   Z  a 发送到 zip job: "done" says busy, a build meanwhile is answered "failed" with busy, the retired helper
#      lives until the zip is whole, says "idle" and ends
#   V  the single-shot mode: 属性 of one file, of 300 files, of the Recycle Bin and of This PC; a sheet comes up
#      at the point of its line (the pointer is elsewhere) and to the front, and the process ends when it closes,
#      or at once when its input closes; a second ask for an open sheet opens nothing more
#   W  a command that leaves a window open without a count on the process reference (属性 of two files chosen
#      in the menu): the helper stays busy and a retired one alive until the window closes
#   C  a packaged command's row comes grey and a "changed" enables or removes it
#   F  the test extension inside the helper: a crash in QueryContextMenu is answered "failed" with crashing at
#      once, then the dump and the CRASH line with the DLL's name come before the pipe closes; a hang leaves the
#      request unanswered and the process alive
#   C and F: run.sh --extra target/wintest-shellext --devmode
if (-not $Part) { $Part = 'RMZVWCF' }
trap { PfTrap $_; continue }
Add-Type -Namespace Sh -Name Fg -MemberDefinition '[DllImport("user32.dll")] public static extern bool AllowSetForegroundWindow(int pid);'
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
# The next line that $want is true for ($_ is the line), $null after $ms. The helper's log lines go to job.log.
function HelperUntil($p, [scriptblock]$want, [int]$ms = 5000) {
  $end = (Get-Date).AddMilliseconds($ms)
  while ((Get-Date) -lt $end) {
    $hl = HelperLine $p ([int][math]::Max(1, ($end - (Get-Date)).TotalMilliseconds))
    if (-not $hl) { if ($p.HasExited) { break }; continue }
    if ($hl.line -eq 'log') { Log "helper $($hl.level): $($hl.text)" }
    if ($hl | Where-Object $want) { return $hl }
  }
  return $null
}
function ShBrief($l) { $s = "$($l | ConvertTo-Json -Compress -Depth 6)" -replace '"bgra":"[^"]{40,}"', '"bgra":"..."'; return $s.Substring(0, [math]::Min(330, $s.Length)) }
function ShMenu() { $h = HelperStart "--menu --dumps `"$PfRun`""; $null = HelperLine $h; return $h }
function ShBuild($p, [int]$id, $paths, $extended = 'false') {
  HelperSend $p ('{"request":"build","id":' + $id + ',"paths":' + (ConvertTo-Json @($paths) -Compress) + ',"extended":' + $extended + ',"first":4096,"last":28671}')
  return (HelperUntil $p { $_.id -eq $id -and $_.line -in 'built', 'failed' } 20000)
}
function ShInvoke($p, [int]$id, [int]$menu, $entry) {
  # What PecoFence does before an invoke: this process may take the foreground, so it can hand it on.
  [G]::mouse_event(0, 0, 0, 0, [UIntPtr]::Zero); $null = [Sh.Fg]::AllowSetForegroundWindow($p.Id)
  HelperSend $p ('{"request":"invoke","id":' + $id + ',"menu":' + $menu + ',"entry":' + [int]$entry + ',"x":400,"y":300,"shift":false,"directory":' + ($PfDesk | ConvertTo-Json) + '}')
  return (HelperUntil $p { $_.id -eq $id } 5000)
}
function ShRow($entries, [scriptblock]$which) { return (@($entries | Where-Object $which) | Select-Object -First 1) }
# 发送到 of menu $menu opened: its rows once a "changed" (or the answer itself) has one that matches.
function ShSendTo($p, [int]$id, [int]$menu, $built, $regex) {
  $send = ShRow $built.entries { $_.sub -and ($_.text -replace '&') -match 'Send to|发送到' }
  HelperSend $p ('{"request":"expand","id":' + $id + ',"menu":' + $menu + ',"sub":' + [int]$send.sub.id + '}')
  $t0 = Get-Date; $x = HelperUntil $p { $_.id -eq $id } 3000; $xms = [int]((Get-Date) - $t0).TotalMilliseconds
  $rows = @($x.entries); $changes = 0
  while (-not (ShRow $rows { $_.text -match $regex }) -and $changes -lt 12) {
    $c = HelperUntil $p { $_.line -eq 'changed' -and $_.menu -eq $menu -and $_.sub -eq $send.sub.id } 3000
    if (-not $c) { break }; $changes++; $rows = @($c.entries)
  }
  return [pscustomobject]@{ answer = $x; ms = $xms; first = @($x.entries).Count; rows = $rows; changes = $changes; ms2 = [int]((Get-Date) - $t0).TotalMilliseconds }
}
function ShEnd($p) { if (-not $p.HasExited) { try { $p.StandardInput.Close() } catch {}; if (-not $p.WaitForExit(3000)) { Stop-Process -Id $p.Id -Force } } }
function ShClean() { Get-ChildItem -LiteralPath $PfDesk -Force -ErrorAction SilentlyContinue | Where-Object { $_.Name -like 'sh *' } | Remove-Item -Recurse -Force -ErrorAction SilentlyContinue }

Case 'setup'
Check 'the helper is part of the build' (Test-Path $Helper) "$Helper"
ShClean
$file = DeskFile 'sh a.txt'

if ($Part -match 'R') {
  Case 'R menu mode'
  $hosts = @(Get-Process dllhost -ErrorAction SilentlyContinue | ForEach-Object { $_.Id })
  $p = HelperStart "--menu --dumps `"$PfRun`""
  $ready = HelperLine $p
  Check 'R the first line is ready, with the protocol version and the process id' ($ready -and $ready.line -eq 'ready' -and $ready.version -eq 1 -and $ready.pid -eq $p.Id) "$($ready | ConvertTo-Json -Compress)"
  HelperSend $p ('{"request":"build","id":7,"paths":[' + ($file | ConvertTo-Json) + '],"extended":false,"first":4096,"last":28671}')
  $a = HelperAnswer $p
  Check 'R a build request gets the answer with its id' ($a -and $a.id -eq 7 -and $a.line -in 'built', 'failed') (ShBrief $a)
  HelperSend $p 'hello, this is no request'
  $l = HelperUntil $p { $_.line -eq 'log' -and $_.level -eq 'warn' } 3000
  Check 'R a line that is no request is logged and skipped' ($l -and -not $p.HasExited) "$($l | ConvertTo-Json -Compress)"
  HelperSend $p '{"request":"expand","id":8,"menu":999,"sub":1}'
  $a = HelperAnswer $p
  Check 'R a request for a menu that is not the last one built fails with its id' ($a -and $a.id -eq 8 -and $a.line -eq 'failed') "$($a | ConvertTo-Json -Compress)"
  # The menu of a folder is kept: Windows starts a process of its own for a packaged command (在终端中打开).
  $null = ShBuild $p 9 (New-Item -ItemType Directory -Force "$PfDesk\sh dir").FullName; Start-Sleep -Milliseconds 1500
  $mine = @(Get-Process dllhost -ErrorAction SilentlyContinue | Where-Object { $hosts -notcontains $_.Id } | ForEach-Object { $_.Id })
  $t0 = Get-Date
  $p.StandardInput.Close()
  $gone = $p.WaitForExit(3000)
  Check 'R the helper ends at once when its input closes' ($gone -and ((Get-Date) - $t0).TotalMilliseconds -lt 1500) "ended: $gone after $([int]((Get-Date) - $t0).TotalMilliseconds) ms, exit code $(if ($gone) { $p.ExitCode })"
  if (-not $gone) { Stop-Process -Id $p.Id -Force }
  $left = $mine; for ($i = 0; $i -lt 30 -and $left.Count; $i++) { Start-Sleep -Milliseconds 500; $left = @($mine | Where-Object { Get-Process -Id $_ -ErrorAction SilentlyContinue }) }
  Check 'R the processes Windows started for the kept menu''s packaged commands end within 15 s of the helper' ($left.Count -eq 0) "started by the folder's menu: $($mine.Count); left $($i * 500) ms after the helper ended: $($left.Count)"
}

if ($Part -match 'M') {
  Case 'M the menu of a text file'
  $p = ShMenu
  $b = ShBuild $p 20 $file 'true'
  $verbs = @($b.entries | ForEach-Object { $_.verb } | Where-Object { $_ })
  $icons = @($b.entries | Where-Object { $_.icon })
  $sized = @($icons | Where-Object { [Convert]::FromBase64String($_.icon.bgra).Length -eq $_.icon.w * $_.icon.h * 4 })
  Log "M rows: $((@($b.entries) | ForEach-Object { if ($_.separator) { '----' } else { "$($_.text)[$($_.verb)]$(if ($_.sub) { '>' })$(if ($_.icon) { '*' })" } }) -join ' | ')"
  Check 'M built has rows with the verbs open and properties' ($b.line -eq 'built' -and $verbs -contains 'open' -and $verbs -contains 'properties') "$(@($b.entries).Count) rows in $($b.ms) ms, modules: $($b.modules -join ' '); verbs: $($verbs -join ' ')"
  Check 'M rows have their icon as pixels, w x h x 4 bytes each' ($icons.Count -ge 1 -and $sized.Count -eq $icons.Count) "rows with an icon: $($icons.Count), of the right size: $($sized.Count); the first: $($icons[0].text) $($icons[0].icon.w)x$($icons[0].icon.h)"
  $s = ShSendTo $p 21 20 $b 'Compressed|压缩'
  Check 'M 发送到: "expanded" answers at once and "changed" brings its rows' ($s.answer.line -eq 'expanded' -and $s.ms -lt 1500 -and @($s.rows).Count -ge 3) "expanded after $($s.ms) ms with $($s.first) rows; $($s.changes) changed lines, after $($s.ms2) ms: $((@($s.rows) | ForEach-Object { $_.text }) -join ' | ')"
  $b2 = ShBuild $p 22 $file 'true'
  $copy = ShRow $b2.entries { $_.verb -eq 'copyaspath' }
  [Windows.Forms.Clipboard]::Clear()
  $a = ShInvoke $p 23 20 $copy.id
  Check 'M an invoke for an older menu fails and runs nothing' ($a.line -eq 'failed' -and -not [Windows.Forms.Clipboard]::ContainsText()) (ShBrief $a)
  $a = ShInvoke $p 24 22 $copy.id
  $d = HelperUntil $p { $_.line -eq 'done' } 8000
  $clip = [Windows.Forms.Clipboard]::GetText()
  Check 'M "Copy as path": accepted, the path is on the clipboard, "done" says in_front' ($a.line -eq 'accepted' -and $clip -eq "`"$file`"" -and $d.in_front -and -not $d.error) "answer: $($a.line); clipboard: $clip; $(ShBrief $d)"
  $t0 = Get-Date; $b3 = ShBuild $p 25 $file
  Check 'M a build right after the command, in the second before "idle", is built' ($b3.line -eq 'built' -and @($b3.entries).Count -ge 10) "$($b3.line) with $(@($b3.entries).Count) rows $([int]((Get-Date) - $t0).TotalMilliseconds) ms after done"
  $i = HelperUntil $p { $_.line -eq 'idle' } 5000
  Check 'M "idle" follows about a second after "done"' ($d.busy -and $i) "busy: $($d.busy); idle after $([int]((Get-Date) - $t0).TotalMilliseconds) ms"
  HelperSend $p '{"request":"retire"}'
  $gone = $p.WaitForExit(3000)
  Check 'M "retire" ends an idle helper' ($gone -and $p.ExitCode -eq 0) "ended: $gone, exit code $(if ($gone) { $p.ExitCode })"
  ShEnd $p
}

if ($Part -match 'Z') {
  Case 'Z a 发送到 zip job'
  $big = "$PfDesk\sh big.bin"; $zip = "$PfDesk\sh big.zip"
  $rng = [System.Security.Cryptography.RandomNumberGenerator]::Create(); $buf = New-Object byte[] (32MB)
  $fs = [IO.File]::Create($big); for ($w = 0; $w -lt 640MB; $w += $buf.Length) { $rng.GetBytes($buf); $fs.Write($buf, 0, $buf.Length) }; $fs.Close()
  $p = ShMenu
  $b = ShBuild $p 30 $big
  $s = ShSendTo $p 31 30 $b 'Compressed|压缩'
  $z = ShRow $s.rows { $_.text -match 'Compressed|压缩' }
  $t0 = Get-Date
  $a = ShInvoke $p 32 30 $z.id
  $d = HelperUntil $p { $_.line -eq 'done' } 20000
  Start-Sleep -Milliseconds 1500
  $busy = ShBuild $p 33 $file
  Check 'Z a build while the zip is made is answered "failed" with busy' ($busy.line -eq 'failed' -and $busy.error -eq 'busy') (ShBrief $busy)
  HelperSend $p '{"request":"retire"}'
  Start-Sleep -Seconds 2
  $alive = -not $p.HasExited
  $i = HelperUntil $p { $_.line -eq 'idle' } 240000; $idleAt = [int]((Get-Date) - $t0).TotalSeconds
  $gone = $p.WaitForExit(3000)
  $whole = $false
  Add-Type -AssemblyName System.IO.Compression.FileSystem
  try { $zf = [IO.Compression.ZipFile]::OpenRead($zip); $whole = (@($zf.Entries).Count -eq 1 -and $zf.Entries[0].Length -eq (Get-Item $big).Length); $zf.Dispose() } catch { Log "Z zip not readable: $_" }
  Check 'Z "done" says busy, the retired helper lives while the zip is made, says "idle" and ends; the zip is whole' ($a.line -eq 'accepted' -and $d.busy -and $alive -and $i -and $idleAt -ge 4 -and $gone -and $whole) "row: $($z.text); $(ShBrief $d); alive 2 s after retire: $alive; idle after $idleAt s; ended: $gone; zip whole: $whole"
  ShEnd $p
}

if ($Part -match 'V') {
  Case 'V the single-shot mode: 属性'
  # One 属性: what came up, whether it was in front, whether the process stayed with it and ended after it.
  function ShProps($paths, [switch]$CloseInput, [switch]$Again) {
    [G]::MoveTo(1200, 600)
    $h = HelperStart "--verb properties --dumps `"$PfRun`""
    [G]::mouse_event(0, 0, 0, 0, [UIntPtr]::Zero); $null = [Sh.Fg]::AllowSetForegroundWindow($h.Id)
    HelperSend $h ('{"paths":' + (ConvertTo-Json @($paths) -Compress) + ',"x":400,"y":300}')
    $sheet = @(); for ($i = 0; $i -lt 40 -and -not $sheet.Count -and -not $h.HasExited; $i++) { Start-Sleep -Milliseconds 250; $sheet = @(ProcTops '#32770' 'pecofence-shell') }
    Start-Sleep -Milliseconds 3000
    if ($Again) { $h2 = HelperStart "--verb properties --dumps `"$PfRun`""; HelperSend $h2 ('{"paths":' + (ConvertTo-Json @($paths) -Compress) + ',"x":800,"y":500}'); $again = $h2.WaitForExit(8000); $sheet = @(ProcTops '#32770' 'pecofence-shell'); if (-not $again) { Stop-Process -Id $h2.Id -Force } }
    $r = [pscustomobject]@{ sheets = $sheet.Count; sheet = "$(if ($sheet.Count) { [W]::Info($sheet[0]) })"; front = [W]::ProcOf([L]::GetForegroundWindow()); alive = (-not $h.HasExited); gone = $false; code = -1; ms = 0 }
    $t0 = Get-Date
    if ($CloseInput) { $h.StandardInput.Close() } else { foreach ($w in $sheet) { [W]::PostMessageW($w, 0x10, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null } }
    $r.gone = $h.WaitForExit(12000); $r.ms = [int]((Get-Date) - $t0).TotalMilliseconds
    if ($r.gone) { $r.code = $h.ExitCode } else { Stop-Process -Id $h.Id -Force }
    foreach ($l in @($h.StandardOutput.ReadToEnd() -split "`n" | Where-Object { $_ })) { Log "helper: $(($l | ConvertFrom-Json).text)" }
    return $r
  }
  $many = "$PfDesk\sh many"; New-Item -ItemType Directory -Force $many | Out-Null
  $files = @(1..300 | ForEach-Object { $f = "$many\sh $_.txt"; Set-Content -LiteralPath $f -Value 'x' -Encoding ASCII; $f })
  foreach ($t in @(@('one file', @($file)), @('300 files', $files), @('the Recycle Bin', @('::{645FF040-5081-101B-9F08-00AA002F954E}')))) {
    $r = ShProps $t[1]
    Check "V 属性 of $($t[0]): the sheet comes up at the point of the line (400,300; the pointer is at 1200,600) and to the front, the process stays while it is open and ends with 0 after it" ($r.sheets -eq 1 -and $r.sheet -match ' 400,300,' -and $r.front -eq 'pecofence-shell' -and $r.alive -and $r.gone -and $r.code -eq 0 -and $r.ms -ge 1500) "$($r | ConvertTo-Json -Compress)"
  }
  $settings = @(Get-Process SystemSettings -ErrorAction SilentlyContinue | ForEach-Object { $_.Id })
  $r = ShProps @('::{20D04FE0-3AEA-1069-A2D8-08002B30309D}')
  Check 'V 属性 of This PC (Settings, another program): the process ends by itself with 0' ($r.sheets -eq 0 -and -not $r.alive -and $r.code -eq 0) "$($r | ConvertTo-Json -Compress)"
  Get-Process SystemSettings -ErrorAction SilentlyContinue | Where-Object { $settings -notcontains $_.Id } | Stop-Process -Force -ErrorAction SilentlyContinue
  $r = ShProps @($file) -Again
  Check 'V a second ask for a sheet that is open: the second process ends by itself, the one sheet stays where it is' ($r.sheets -eq 1 -and $r.sheet -match ' 400,300,' -and $r.alive -and $r.code -eq 0) "$($r | ConvertTo-Json -Compress)"
  $r = ShProps @($file) -CloseInput
  Check 'V a single-shot process with a sheet open ends at once when its input closes' ($r.sheets -eq 1 -and $r.gone -and $r.ms -lt 1500 -and -not @(ProcTops '#32770' 'pecofence-shell').Count) "$($r | ConvertTo-Json -Compress)"
}

if ($Part -match 'W') {
  Case 'W a window a command leaves open'
  $p = ShMenu
  $b = ShBuild $p 70 @($file, (DeskFile 'sh b.txt'))
  $a = ShInvoke $p 71 70 (ShRow $b.entries { $_.verb -eq 'properties' }).id
  $ret = HelperUntil $p { $_.line -eq 'log' -and $_.text -match 'invoke: returned' } 8000
  $sheet = @(); for ($i = 0; $i -lt 40 -and -not $sheet.Count; $i++) { Start-Sleep -Milliseconds 250; $sheet = @(ProcTops '#32770' 'pecofence-shell') }
  HelperSend $p '{"request":"retire"}'
  $early = HelperUntil $p { $_.line -eq 'idle' } 4000
  $alive = -not $p.HasExited; $still = @(ProcTops '#32770' 'pecofence-shell').Count
  foreach ($w in $sheet) { [W]::PostMessageW($w, 0x10, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null }
  $t0 = Get-Date; $idle = HelperUntil $p { $_.line -eq 'idle' } 6000; $gone = $p.WaitForExit(3000)
  Check 'W a sheet that holds no count on the process reference: no "idle" and no end while it is open, though the helper is retired; both come when it closes' ($a.line -eq 'accepted' -and $ret.text -match 'references=0 ' -and $sheet.Count -eq 1 -and -not $early -and $alive -and $still -eq 1 -and $idle -and $gone) "answer: $($a.line); $($ret.text -replace '^.*returned ', ''); sheets: $($sheet.Count); idle within 4 s of retire: $([bool]$early); alive: $alive, sheet still open: $still; after it closed: idle $([bool]$idle) after $([int]((Get-Date) - $t0).TotalMilliseconds) ms, ended $gone"
  ShEnd $p
}

if ($Part -match 'C') {
  Case 'C a packaged command'
  $Pkg = "$PfRun\pkg"; $PkgName = 'PecoFence.TestCommand'; $RowText = 'PF command test'
  New-Item -ItemType Directory -Force $Pkg | Out-Null
  Copy-Item "$PfExtra\pf_shellext_fault.dll", "$PfExtra\pf_old_dialog.exe", "$PfExtra\AppxManifest.xml" $Pkg -Force
  $logo = New-Object System.Drawing.Bitmap 150, 150; $logo.Save("$Pkg\logo.png", [System.Drawing.Imaging.ImageFormat]::Png); $logo.Dispose()
  Set-Content "$Pkg\command.txt" 'always' -Encoding ASCII
  Get-AppxPackage -Name $PkgName | Remove-AppxPackage
  $regError = ''
  try { Add-AppxPackage -Register "$Pkg\AppxManifest.xml" -ErrorAction Stop } catch { $regError = "$_" }
  Check 'C the test command is registered as a package for pf (run.sh --extra target/wintest-shellext --devmode)' ([bool](Get-AppxPackage -Name $PkgName)) "$regError"
  # Windows takes a new package's commands in over the next seconds: menus until one has the row.
  Start-Sleep -Seconds 12
  $p = ShMenu
  for ($id = 41; $id -le 45; $id++) { $b = ShBuild $p $id $file; if (ShRow $b.entries { $_.text -eq $RowText }) { break }; Start-Sleep -Seconds 4 }
  foreach ($m in @(@('pending-slow', 'enabled'), @('pending-hidden', 'gone'))) {
    Start-Sleep -Milliseconds 2200; Set-Content "$Pkg\command.txt" $m[0] -Encoding ASCII
    $id++; $b = ShBuild $p $id $file
    $row = ShRow $b.entries { $_.text -eq $RowText }
    $t0 = Get-Date; $c = HelperUntil $p { $_.line -eq 'changed' -and $_.menu -eq $id -and $_.sub -eq 0 } 6000
    $after = ShRow $c.entries { $_.text -eq $RowText }
    $now = if (-not $c) { 'no changed line' } elseif (-not $after) { 'gone' } elseif ($after.grey) { 'grey' } else { 'enabled' }
    Check "C a command that answers late ($($m[0])): its row comes grey, and a `"changed`" has it $($m[1])" ($row -and $row.grey -and $now -eq $m[1]) "built in $($b.ms) ms, row there: $([bool]$row), grey: $($row.grey); $([int]((Get-Date) - $t0).TotalMilliseconds) ms later: $now"
  }
  ShEnd $p
  Start-Sleep -Seconds 2
  Get-AppxPackage -Name $PkgName | Remove-AppxPackage
  Check 'C the test package is gone' (-not (Get-AppxPackage -Name $PkgName)) ''
}

if ($Part -match 'F') {
  Case 'F the test extension inside the helper'
  $ExtDir = "$PfRun\ext"; $ExtClsid = 'HKCU\Software\Classes\CLSID\{7C0F1E5A-51B6-4E0C-9C55-70F5C0F3A167}'; $ExtKey = 'HKCU\Software\Classes\*\shellex\ContextMenuHandlers\PfFaultTest'
  New-Item -ItemType Directory -Force $ExtDir | Out-Null; Copy-Item "$PfExtra\pf_shellext_fault.dll" $ExtDir -Force
  & reg.exe query 'HKCU\Software\Classes\*' 2>$null | Out-Null; $hadStar = ($LASTEXITCODE -eq 0)
  & reg.exe add "$ExtClsid\InprocServer32" /ve /d "$ExtDir\pf_shellext_fault.dll" /f | Out-Null
  & reg.exe add "$ExtClsid\InprocServer32" /v ThreadingModel /d Apartment /f | Out-Null
  & reg.exe add $ExtKey /ve /d (Split-Path -Leaf $ExtClsid) /f | Out-Null
  $p = ShMenu
  $b = ShBuild $p 60 $file
  Check 'F the row of another program''s extension is in the menu, and its DLL among the modules the build loaded' ((ShRow $b.entries { $_.text -match 'fault test' }) -and $b.modules -contains 'pf_shellext_fault.dll') "modules: $($b.modules -join ' '); rows: $((@($b.entries) | ForEach-Object { $_.text }) -join ' | ')"
  ShEnd $p
  Set-Content "$ExtDir\fault.txt" 'QueryContextMenu' -Encoding ASCII
  $p = ShMenu
  HelperSend $p ('{"request":"build","id":61,"paths":' + (ConvertTo-Json @($file) -Compress) + ',"extended":false,"first":4096,"last":28671}')
  $a = HelperUntil $p { $_.id -eq 61 -or ($_.line -eq 'log' -and $_.text -match 'CRASH') } 15000
  $crash = HelperUntil $p { $_.line -eq 'log' -and $_.text -match 'CRASH' } 15000
  $gone = $p.WaitForExit(5000)
  Check 'F a crash in QueryContextMenu: the build is answered "failed" with crashing before the dump is written and the CRASH line comes' ($a.line -eq 'failed' -and $a.error -eq 'crashing' -and $crash) "the first of the two lines: $(ShBrief $a)"
  $dump = Get-ChildItem "$PfRun\crash-shell-*.dmp" -ErrorAction SilentlyContinue | Sort-Object LastWriteTime | Select-Object -Last 1
  Check 'F the CRASH line names the DLL and the request and comes as a log line before the pipe closes; the helper ends with C0000005; its dump is there' ($crash -and $crash.level -eq 'error' -and $crash.text -match 'at=pf_shellext_fault\.dll\+0x' -and $crash.text -match 'ItemMenu' -and $crash.text -match 'module_owner=\S*other' -and $gone -and $p.ExitCode -eq -1073741819 -and $dump.Length -gt 0) "ended: $gone, exit code $(if ($gone) { '{0:X8}' -f $p.ExitCode }); dump $($dump.Name) of $($dump.Length) bytes; $(ShBrief $crash)"
  ShEnd $p
  Set-Content "$ExtDir\fault.txt" 'QueryContextMenu hang' -Encoding ASCII
  $p = ShMenu
  HelperSend $p ('{"request":"build","id":62,"paths":' + (ConvertTo-Json @($file) -Compress) + ',"extended":false,"first":4096,"last":28671}')
  $a = HelperUntil $p { $_.id -eq 62 } 7000
  $alive = -not $p.HasExited; $t0 = Get-Date; $p.StandardInput.Close(); $gone = $p.WaitForExit(3000); $ms = [int]((Get-Date) - $t0).TotalMilliseconds
  Check 'F a hang in QueryContextMenu: the request stays unanswered and the helper alive; it still ends at once when its input closes' (-not $a -and $alive -and $gone -and $ms -lt 1500) "answer in 7 s: $(ShBrief $a); alive: $alive; ended $ms ms after its input closed: $gone"
  if (-not $gone) { Stop-Process -Id $p.Id -Force }
  & reg.exe delete $ExtKey /f 2>$null | Out-Null; & reg.exe delete $ExtClsid /f 2>$null | Out-Null
  if (-not $hadStar) { & reg.exe delete 'HKCU\Software\Classes\*' /f 2>$null | Out-Null }
  & reg.exe query $ExtClsid 2>$null | Out-Null
  Check 'F the test extension is unregistered' ($LASTEXITCODE -ne 0) ''
}

Case 'cleanup'
ShClean
Check 'no helper is left' (-not (Get-Process pecofence-shell -ErrorAction SilentlyContinue)) ''
