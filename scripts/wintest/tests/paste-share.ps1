# A paste of files from a share, or into a folder fence on one, and a drop into such a fence: PecoFence asks the share on a thread of its own, so the
# fences answer while the share does not. Up to 0.5.6 the paste asked on the thread of the windows: into a fence on a
# share that had gone silent it stood 21.0 s (2026-12-05), and with a file of a server that is not there as long.
#   part D  a file of a server that does not answer (needs no share: an address nobody has): Ctrl+V twice, one paste,
#           and a notice says that it failed
#   part L  \\localhost: a copy, a cut, a copy within the folder, a name that is taken, a file that is gone
#   part S  a fence on a share whose server goes silent for a while: a paste, pressed twice; Esc after a cut; another
#           clipboard meanwhile; the fence deleted meanwhile; its tab switched meanwhile
#   part F  the same share: a file of another program dropped into its fence, twice; a file of the share dropped into a
#           fence of icons
#   part G  the server gives no answer for 100 seconds, on the connection that is there: the paste is given up after a
#           minute, with a notice
# Parts L, S, F and G are manual: L needs a share pfshare of C:\pfshare on the box (made as Administrator:
# New-SmbShare pfshare -Path C:\pfshare -FullAccess Everyone), the others a share on another computer that pf may write to:
#   run.sh --var Part=DLSFG --var 'Share=\\172.31.34.245\quiet' tests/paste-share.ps1
# A loop on that computer, run as Administrator, does what the files in the share's folder _req ask for, one line each:
# block <seconds> (no answer on port 445 for that long: a rule of Windows Firewall that blocks the port and then
# Restart-Service LanmanServer -Force, because the rule leaves connections alone that are there already; or iptables as
# in fb267-share-no-notices.ps1); hole <seconds> <address> (no answer to that computer for that long, on the
# connections that are there too: New-NetNeighbor with a network card address that nobody has). Windows answers what it knows of the share for ten seconds from its own memory, which
# would hide the silence: on the box, as Administrator,
# Set-SmbClientConfiguration -FileInfoCacheLifetime 0 -FileNotFoundCacheLifetime 0 -DirectoryCacheLifetime 0 -Force
if (-not (Get-Variable Part -ErrorAction SilentlyContinue)) { $Part = 'D' }
if (-not (Get-Variable Share -ErrorAction SilentlyContinue)) { $Share = '' }
if (-not (Get-Variable Dead -ErrorAction SilentlyContinue)) { $Dead = '\\172.31.255.250\quiet' }
$PfAllowSlowUi = $true
trap { PfTrap $_; continue }
. C:\pf\kit\user.ps1
Add-Type -AssemblyName System.Windows.Forms
$Src = 'C:\pf\run\psrc'; $PfDesk = [Environment]::GetFolderPath('Desktop')
function ClipSet([string[]]$paths, [bool]$cut) {
  $d = New-Object Windows.Forms.DataObject
  $list = New-Object Collections.Specialized.StringCollection; foreach ($p in $paths) { $list.Add($p) | Out-Null }
  $d.SetFileDropList($list)
  $d.SetData('Preferred DropEffect', (New-Object IO.MemoryStream (, [byte[]]@($(if ($cut) { 2 } else { 5 }), 0, 0, 0))))
  [Windows.Forms.Clipboard]::SetDataObject($d, $true)
}
function LogN() { return @(Get-Content (PfLogPath) -Encoding UTF8).Count }
function Since($n, $what) { return @(Get-Content (PfLogPath) -Encoding UTF8 | Select-Object -Skip $n | Where-Object { $_ -match $what }) }
function Until([scriptblock]$test, $sec = 10) { $sw = [Diagnostics.Stopwatch]::StartNew(); while ($sw.ElapsedMilliseconds -lt $sec * 1000) { if (& $test) { return [int]$sw.ElapsedMilliseconds }; Start-Sleep -Milliseconds 100 }; return -1 }
# The longest time the UI thread was busy since log line $n, in ms (0: never 8 ms).
function Longest($n) { $m = @(Since $n 'slow (message|command) ms=|UI thread responding again ms=' | ForEach-Object { if ($_ -match ' ms=([\d.]+)') { [double]$Matches[1] } }); if ($m.Count) { return ($m | Measure-Object -Maximum).Maximum }; return 0 }
function Blank($fence) { $r = (FenceGet $fence).windowRect; return @([int]($r.x + $r.w - 30), [int]($r.y + $r.h - 30)) }
function PasteIn($fence) { $p = Blank $fence; [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 400; Chord 0x11 0x56 }
function Files($fence) { return @(@(PfJson item list --fence $fence) | Where-Object { $_ -and $_.fileName } | ForEach-Object { "$($_.fileName)" }) }
function OpWins() { return @(foreach ($cls in '#32770', 'OperationStatusWindow') { foreach ($h in @([W]::Tops($cls))) { if ([G]::IsWindowVisible($h)) { $h } } }) }
# PecoFence answers a command (a second program's look at its UI thread), in ms.
function Ping() { $sw = [Diagnostics.Stopwatch]::StartNew(); PfJson status | Out-Null; return [int]$sw.ElapsedMilliseconds }
# Another program's window: a press on it starts a drag of the files that C:\pf\run\psrc\drag.txt names.
function StartSource() {
  Set-Content "$Src\source.ps1" -Encoding UTF8 -Value @'
Add-Type -AssemblyName System.Windows.Forms
$f = New-Object Windows.Forms.Form
$f.Text = 'PfShareSource'; $f.StartPosition = 'Manual'; $f.Location = New-Object Drawing.Point(120, 420); $f.Size = New-Object Drawing.Size(240, 150); $f.TopMost = $true
$f.Add_MouseDown({
  $d = New-Object Windows.Forms.DataObject; $c = New-Object Collections.Specialized.StringCollection
  foreach ($p in [IO.File]::ReadAllLines('C:\pf\run\psrc\drag.txt')) { [void]$c.Add($p) }
  $d.SetFileDropList($c); [void]$f.DoDragDrop($d, [Windows.Forms.DragDropEffects]'Copy, Move')
})
[Windows.Forms.Application]::Run($f)
'@
  $script:Source = Start-Process powershell.exe -ArgumentList '-NoProfile', '-STA', '-WindowStyle', 'Hidden', '-File', "$Src\source.ps1" -PassThru
  $null = Until { [G]::FindWindowW([NullString]::Value, 'PfShareSource') -ne [IntPtr]::Zero } 20; Start-Sleep -Milliseconds 500
}
function DropOn($fence, [string]$file) { [IO.File]::WriteAllText("$Src\drag.txt", $file); $p = Blank $fence; DragTo 240 510 $p[0] $p[1] }
function CloseOps() { for ($i = 0; $i -lt 6 -and (OpWins).Count; $i++) { foreach ($h in OpWins) { [L]::PostMessageW($h, 0x10, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null }; Start-Sleep -Milliseconds 700 } }

Case 'setup'
CloseWindows
New-Item -ItemType Directory -Force $Src | Out-Null
PfStart
Pf settings set featureTips false | Out-Null
ClearFences | Out-Null
Pf fence create --title Loose --rect '620,40,420,300' | Out-Null
$null = PfWaitLog 'shell menu prewarmed|shell menu prewarm failed|shell menu not prewarmed' 60
Check 'the library of the clipboard''s first use is read ahead' ((PfWaitLog 'clipboard: the library of its first use read ahead' 15) -and @(Since 0 'first use read ahead .*read=true').Count) ''

if ($Part -match 'D') {
  Case 'D a file of a server that is not there'
  $n = LogN
  ClipSet @("$Dead\a\ps dead.txt") $false
  PasteIn 'Loose'; Start-Sleep -Milliseconds 700; $ping = Ping
  PasteIn 'Loose'; Start-Sleep -Seconds 3; $ping = [math]::Max($ping, (Ping))
  $again = @(Since $n 'pressed again while the first one waits').Count
  $back = Until { @(Since $n 'paste: the share answered').Count } 70
  $said = Until { @(Since $n 'the taskbar answered what="notice"').Count } 60
  Shot 'D-the-notice'
  $failed = @(Since $n 'move to desktop failed').Count
  Check 'D: the fences answer while the server does not' ((Longest $n) -lt 300 -and $ping -lt 1500) "longest stop $(Longest $n) ms; a command took $ping ms; the share's answer after $back ms"
  Check 'D: Ctrl+V twice is one paste, and a notice says that it failed' ($again -ge 1 -and $failed -eq 1 -and $said -ge 0) "second press left to the first: $again; copies that failed: $failed; notice after $said ms more"
  CloseOps; Start-Sleep -Seconds 1
}

# A folder fence on $root\$name, on its own or as the shown tab of a group with 'Tabbed'.
function ShareFence($root, $name, $rect = '620,380,420,300') {
  New-Item -ItemType Directory -Force "$root\$name" | Out-Null
  Pf fence create --title $name --portal "$root\$name" --rect $rect | Out-Null
  Start-Sleep -Seconds 3
}

if ($Part -match 'L') {
  Case 'L a share that answers'
  $root = '\\localhost\pfshare\' + "r$(Get-Random)"
  ShareFence $root 'ps here'
  Set-Content "$root\from.txt" 'x'; Set-Content "$root\cut.txt" 'x'; Set-Content "$Src\into.txt" 'x'; Set-Content "$Src\taken.txt" 'new'; Set-Content "$root\ps here\taken.txt" 'old'
  Start-Sleep -Seconds 2; $n = LogN
  ClipSet @("$root\from.txt") $false; PasteIn 'Loose'
  $t = Until { (Test-Path "$PfDesk\from.txt") -and (Files 'Loose') -contains 'from.txt' } 15; Start-Sleep -Milliseconds 800
  Check 'L: a copy from the share is in the fence and selected' ($t -ge 0 -and @(Since $n 'pasted files selected').Count) "after $t ms"
  $n = LogN; ClipSet @("$root\cut.txt") $true; PasteIn 'Loose'
  $t = Until { (Test-Path "$PfDesk\cut.txt") -and -not (Test-Path "$root\cut.txt") } 15; Start-Sleep -Milliseconds 800
  Check 'L: a cut from the share moves the file and empties the clipboard' ($t -ge 0 -and -not [Windows.Forms.Clipboard]::ContainsFileDropList()) "after $t ms; files on the clipboard: $([Windows.Forms.Clipboard]::ContainsFileDropList())"
  $n = LogN; ClipSet @("$Src\into.txt") $false; PasteIn 'ps here'
  $t = Until { (Test-Path "$root\ps here\into.txt") -and (Files 'ps here') -contains 'into.txt' } 15; Start-Sleep -Milliseconds 1200
  Check 'L: a copy into the fence on the share is there and selected' ($t -ge 0 -and @(Since $n 'pasted files selected').Count) "after $t ms"
  $n = LogN; ClipSet @("$root\ps here\into.txt") $false; PasteIn 'ps here'
  $t = Until { @(Files 'ps here' | Where-Object { $_ -match '^into - ' }).Count } 15; Start-Sleep -Milliseconds 1200
  $copy = @(Files 'ps here' | Where-Object { $_ -match '^into - ' })
  Check 'L: a copy within the folder makes a second file, selected' ($t -ge 0 -and $copy.Count -eq 1 -and @(Since $n 'pasted files selected|pasted copies found').Count) "$($copy -join ', ')"
  $n = LogN; ClipSet @("$Src\taken.txt") $false; PasteIn 'ps here'
  $t = Until { (OpWins).Count } 12; Start-Sleep -Milliseconds 500; Shot 'L-taken'; CloseOps; Start-Sleep -Seconds 1
  Check 'L: a name that is taken: Windows asks, and a cancelled question leaves the file and selects nothing' ($t -ge 0 -and "$(Get-Content "$root\ps here\taken.txt")" -eq 'old' -and -not @(Since $n 'pasted files selected').Count) "question after $t ms; the file says $(Get-Content "$root\ps here\taken.txt")"
  $n = LogN; ClipSet @("$root\gone.txt") $false; PasteIn 'Loose'
  $t = Until { @(Since $n 'move to desktop failed').Count -and @(Since $n 'the taskbar answered what="notice"').Count } 12; CloseOps
  Check 'L: a file that is gone: a notice says so' ($t -ge 0 -and @(Since $n 'missing=1').Count) "after $t ms"
  StartSource; Set-Content "$Src\drop.txt" 'x'; $n = LogN
  DropOn 'ps here' "$Src\drop.txt"
  $t = Until { (Test-Path "$root\ps here\drop.txt") -and (Files 'ps here') -contains 'drop.txt' } 15; Start-Sleep -Milliseconds 1200
  Check 'L: a file dropped into the fence on the share is there and selected' ($t -ge 0 -and @(Since $n 'pasted files selected').Count) "after $t ms"
  $n = LogN; DropOn 'ps here' "$Src\taken.txt"
  $t = Until { (OpWins).Count } 12; Start-Sleep -Milliseconds 500; CloseOps; Start-Sleep -Seconds 1
  Check 'L: a dropped file whose name is taken: Windows asks, and a cancelled question leaves the file and selects nothing' ($t -ge 0 -and "$(Get-Content "$root\ps here\taken.txt")" -eq 'old' -and -not @(Since $n 'pasted files selected').Count) "question after $t ms"
  Stop-Process -Id $script:Source.Id -Force -ErrorAction SilentlyContinue
  Check 'L: no stop of the fences' ((Longest $n) -lt 300) "$(Longest $n) ms"
  Pf fence delete 'ps here' | Out-Null; Remove-Item $root -Recurse -Force
}

if ($Part -match '[SFG]' -and $Share) { $root = "$Share\r$(Get-Random)"; New-Item -ItemType Directory -Force $root | Out-Null }
# The server answers nothing for $sec seconds from now on; Back waits until it answers again.
function Silent($sec, $how = 'block', $who = '') { $script:until = (Get-Date).AddSeconds($sec); Set-Content "$Share\_req\$(Get-Random).req" "$how $sec $who".Trim(); Start-Sleep -Milliseconds $(if ($how -eq 'hole') { 12000 } else { 1500 }) }
function Back() { $left = ($script:until - (Get-Date)).TotalSeconds + 3; if ($left -gt 0) { Start-Sleep -Seconds $left }; Log "the server answers again after $(Until { Test-Path $root } 90) ms" }
if ($Part -match 'S' -and $Share) {
  Case 'S a share that goes silent'
  ShareFence $root 'ps one'
  Set-Content "$Src\s1.txt" 'x'; $n = LogN
  ClipSet @("$Src\s1.txt") $false; Silent 25
  PasteIn 'ps one'; Start-Sleep -Milliseconds 800; $ping = Ping; Chord 0x11 0x56; Start-Sleep -Seconds 4; $ping = [math]::Max($ping, (Ping))
  $long = Longest $n; Shot 'S-silent'; Back
  $t = Until { Test-Path "$root\ps one\s1.txt" } 60; Start-Sleep -Seconds 3
  Check 'S: the fences answer while the share is silent' ($long -lt 300 -and (Longest $n) -lt 300 -and $ping -lt 1500) "longest stop $(Longest $n) ms; a command took $ping ms"
  Check 'S: the file is there once the share is back, pasted once' ($t -ge 0 -and @(Get-ChildItem "$root\ps one").Count -eq 1 -and @(Since $n 'pressed again while').Count -ge 1 -and -not (OpWins).Count) "after $t ms: $(@(Get-ChildItem "$root\ps one" | ForEach-Object Name) -join ', ')"
  CloseOps

  # Esc after the cut: PecoFence's own cut of an icon.
  Set-Content "$PfDesk\s2.txt" 'x'; Start-Sleep -Seconds 2; Pf item move "$PfDesk\s2.txt" --to Loose | Out-Null; Start-Sleep -Seconds 1; $n = LogN
  $p = ItemPt 'Loose' 's2'; [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 400; Chord 0x11 0x58; Start-Sleep -Milliseconds 800
  Silent 25; PasteIn 'ps one'; Start-Sleep -Seconds 1
  # (Esc takes a cut back in the fence that has its icons.)
  $p = Blank 'Loose'; [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 400; [G]::Press(0x1B); Start-Sleep -Milliseconds 500
  $esc = @(Since $n 'Esc: cut taken back').Count; Back; $null = Until { @(Since $n 'the paste was taken back|paste: the share answered').Count } 60; Start-Sleep -Seconds 3
  Check 'S: Esc after the cut takes the paste back' ($esc -ge 1 -and (Test-Path "$PfDesk\s2.txt") -and -not (Test-Path "$root\ps one\s2.txt") -and @(Since $n 'the paste was taken back').Count -eq 1) "Esc: $esc; file on the desktop: $(Test-Path "$PfDesk\s2.txt")"

  # Something else on the clipboard meanwhile: what was pasted comes, the clipboard stays.
  $n = LogN; $p = ItemPt 'Loose' 's2'; [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 400; Chord 0x11 0x58; Start-Sleep -Milliseconds 800
  Silent 25; PasteIn 'ps one'; Start-Sleep -Seconds 1; [Windows.Forms.Clipboard]::SetText('kept'); Back
  $t = Until { Test-Path "$root\ps one\s2.txt" } 60; Start-Sleep -Seconds 2
  Check 'S: another clipboard meanwhile: the cut file has moved and the clipboard is left alone' ($t -ge 0 -and -not (Test-Path "$PfDesk\s2.txt") -and [Windows.Forms.Clipboard]::GetText() -eq 'kept') "after $t ms; clipboard '$([Windows.Forms.Clipboard]::GetText())'"

  # The tab switched, then the fence deleted, while the share is silent.
  Pf fence create --title Tabbed --rect '1080,40,420,300' | Out-Null; ShareFence $root 'ps two' '1080,380,420,300'
  Pf fence merge 'ps two' --into 'Tabbed' | Out-Null; Start-Sleep -Seconds 2
  Set-Content "$Src\s3.txt" 'x'; $n = LogN; ClipSet @("$Src\s3.txt") $false
  Silent 25; PasteIn 'Tabbed'
  if (-not @(Since $n 'asked on a thread of its own').Count) { Chord 0x11 0x09; Start-Sleep -Milliseconds 500; Remove-Item "$PfDesk\s3.txt" -ErrorAction SilentlyContinue; PasteIn 'Tabbed' }
  Start-Sleep -Seconds 1; Chord 0x11 0x09; Start-Sleep -Milliseconds 500; Back
  $t = Until { Test-Path "$root\ps two\s3.txt" } 60
  Check 'S: another tab shown meanwhile: the file goes into the folder it was pasted into' ($t -ge 0 -and -not (Test-Path "$PfDesk\s3.txt")) "after $t ms"
  Set-Content "$Src\s4.txt" 'x'; $n = LogN; ClipSet @("$Src\s4.txt") $false
  Silent 25; PasteIn 'ps one'; Start-Sleep -Seconds 1; Pf fence delete 'ps one' | Out-Null; $ping = Ping; Back
  $null = Until { @(Since $n 'paste: the share answered').Count } 60; Start-Sleep -Seconds 3
  Check 'S: the fence deleted meanwhile: nothing is pasted, no window' (-not (Test-Path "$root\ps one\s4.txt") -and -not (Test-Path "$PfDesk\s4.txt") -and -not (OpWins).Count -and (PfAlive)) "a command took $ping ms; longest stop $(Longest $n) ms"
  Pf fence delete 'ps two' | Out-Null; Pf fence delete 'Tabbed' | Out-Null
}
if ($Part -match 'F' -and $Share) {
  Case 'F files dropped while the share is silent'
  # (The hint that counts dropped files asked what each of them is.)
  Pf settings set featureTips true | Out-Null
  ShareFence $root 'ps drop'; StartSource
  Set-Content "$Src\f1.txt" 'x'; Set-Content "$root\f2.txt" 'x'; Start-Sleep -Seconds 1; $n = LogN
  Silent 25; DropOn 'ps drop' "$Src\f1.txt"; Start-Sleep -Milliseconds 800; $ping = Ping
  DropOn 'ps drop' "$Src\f1.txt"; Start-Sleep -Seconds 3; $ping = [math]::Max($ping, (Ping)); $again = @(Since $n 'the same files again while').Count; Back
  $t = Until { Test-Path "$root\ps drop\f1.txt" } 60; Start-Sleep -Seconds 3
  Check 'F: the fences answer while the share is silent' ((Longest $n) -lt 300 -and $ping -lt 1500) "longest stop $(Longest $n) ms; a command took $ping ms"
  Check 'F: the dropped file is there once the share is back, once and selected' ($t -ge 0 -and $again -eq 1 -and @(Get-ChildItem "$root\ps drop").Count -eq 1 -and -not (OpWins).Count -and @(Since $n 'pasted files selected').Count) "after $t ms: $(@(Get-ChildItem "$root\ps drop" | ForEach-Object Name) -join ', '); second drop left to the first: $again"
  CloseOps; $n = LogN
  Silent 25; DropOn 'Loose' "$root\f2.txt"; Start-Sleep -Milliseconds 800; $ping = Ping; Start-Sleep -Seconds 3; $ping = [math]::Max($ping, (Ping)); Back
  $t = Until { Test-Path "$PfDesk\f2.txt" } 60; $said = @(Since $n 'move to desktop failed').Count
  Check 'F: a file of the silent share dropped into a fence of icons: no stop of the fences, and the file comes or a notice says that it failed' ((Longest $n) -lt 300 -and $ping -lt 1500 -and ($t -ge 0 -or $said)) "longest stop $(Longest $n) ms; a command took $ping ms; file after $t ms; failed: $said"
  Stop-Process -Id $script:Source.Id -Force -ErrorAction SilentlyContinue
  CloseOps; Pf fence delete 'ps drop' | Out-Null; Pf settings set featureTips false | Out-Null
}
if ($Part -match 'G' -and $Share) {
  Case 'G no answer for more than a minute'
  $me = @(Get-NetIPAddress -AddressFamily IPv4 | Where-Object { $_.IPAddress -notmatch '^(127|169)\.' })[0].IPAddress
  ShareFence $root 'ps late'; Set-Content "$Src\g1.txt" 'x'; $n = LogN; ClipSet @("$Src\g1.txt") $false
  Silent 100 'hole' $me; PasteIn 'ps late'; Start-Sleep -Seconds 2; $ping = Ping
  $t = Until { @(Since $n 'paste: the share answered').Count } 150; Start-Sleep -Seconds 1; Shot 'G-given-up'; $ping = [math]::Max($ping, (Ping))
  $late = @(Since $n 'paste: the share answered.*late=true').Count; $said = @(Since $n 'the taskbar answered what="notice"').Count
  Back; Start-Sleep -Seconds 3
  Check 'G: after a minute the paste is given up, with a notice, and the file does not come later' ($late -eq 1 -and $said -ge 1 -and -not (Test-Path "$root\ps late\g1.txt")) "answer after $([math]::Round($t / 1000)) s, too late: $late; notices: $said"
  Check 'G: the fences answer all along' ((Longest $n) -lt 300 -and $ping -lt 1500) "longest stop $(Longest $n) ms; a command took $ping ms"
  Pf fence delete 'ps late' | Out-Null
}
# (Its window stays on top: left behind by a run that failed half way, it covered the fences of the next lines.)
if ($script:Source) { Stop-Process -Id $script:Source.Id -Force -ErrorAction SilentlyContinue }
if ($Part -match '[SFG]' -and $Share) { Remove-Item $root -Recurse -Force -ErrorAction SilentlyContinue }
[Windows.Forms.Clipboard]::Clear()
PfQuit