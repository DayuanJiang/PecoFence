# Feedback #267: a folder fence on a share whose server sends no change notices (a scanner's or
# a NAS's share) showed what was in the folder when the fence was made or PecoFence started and
# nothing that came later, F5 or not: no notice ever came, and Windows answers every listing of
# such a folder from the copy it has for as long as a watch started after that copy is under way.
# A folder on a share (place unc or network) is now listed again once a minute, when the pointer
# comes onto its fence and on F5, each time behind a new watch and away from the UI thread, and
# "portal refreshed" names the place.
#
# Manual: it needs such a share that the box can reach, and files that come to it on the server
# itself, as a scanner's do. A Linux server with Samba does:
#   [global]  kernel change notify = no      (Samba then reports only what SMB clients change)
#   [quiet]   path = /srv/quiet  /  read only = no  /  valid users = scan  /  force user = scan
# and a loop there, run as root, that stands in for the scanner. The steps ask it through files
# in the share's _req folder (which no fence shows), one line each: make <path>, del <path>,
# block <seconds> (the server stops answering: iptables drops port 445 for that long), die <seconds>
# (the server closes its connections, so Windows learns at once that the watch has ended, and
# then answers no new connection for that long):
#   cd /srv/quiet; mkdir -p _req; chmod 777 _req
#   while :; do for r in _req/*.req; do [ -f "$r" ] || continue; read -r verb arg < "$r"; rm -f "$r"; arg=${arg%$'\r'}
#     case "$verb" in make) echo scan > "$arg";; del) rm -f "$arg";;
#       block) iptables -I INPUT -p tcp --dport 445 -j DROP; sleep "$arg"; iptables -D INPUT -p tcp --dport 445 -j DROP;;
#       die) iptables -I INPUT -p tcp --dport 445 --syn -j DROP; systemctl stop smbd; sleep "$arg"; systemctl start smbd; iptables -D INPUT -p tcp --dport 445 --syn -j DROP;; esac
#   done; sleep 0.3; done
#   run.sh --var 'Share=\\172.31.47.1\quiet' --var ShareUser=scan --var SharePw=... tests/fb267-share-no-notices.ps1
# Part F (--var Block=1, three minutes more): the server stops answering for a while.
# Part G (--var Die=1, four minutes more): the server closes its connections and stops answering.
# The watch ends at once then, and up to 0.5.5 PecoFence read every folder fence again on the
# thread of its windows, each try at the share waiting until the network gave up (63 s without
# an answer on 67317b36). When the server is back the folder is watched again at once.
# Part H (--var Refuse=1, three minutes more; the server then refuses watches: Samba's option
# "change notify = no" in [global], it is not a share option; the watch ends at its start with
# error 1): the watch is tried again later and later (up to 0.5.5 once a minute, each try with
# a re-read of every folder fence), and the folder is still listed every minute.
# Part T (--var Start=1, four minutes more): PecoFence is started while the server answers no
# connection, as at a sign-in while the NAS is off. Up to 0.5.5 the start read every folder
# fence on the thread of its windows before the first fence showed.
# --var Rec=before / after records parts A, B and E for the before / after animation.
if (-not (Get-Variable Share -ErrorAction SilentlyContinue)) { $Share = '' }
if (-not (Get-Variable ShareUser -ErrorAction SilentlyContinue)) { $ShareUser = '' }
if (-not (Get-Variable SharePw -ErrorAction SilentlyContinue)) { $SharePw = '' }
if (-not (Get-Variable Block -ErrorAction SilentlyContinue)) { $Block = '' }
if (-not (Get-Variable Die -ErrorAction SilentlyContinue)) { $Die = '' }
if (-not (Get-Variable Refuse -ErrorAction SilentlyContinue)) { $Refuse = '' }
if (-not (Get-Variable Start -ErrorAction SilentlyContinue)) { $Start = '' }
if (-not (Get-Variable Rec -ErrorAction SilentlyContinue)) { $Rec = '' }
if ($Rec) { . C:\pf\kit\rec.ps1 }
function RecM($text) { if ($Rec) { RecMark $text } }

function FenceFiles($fid) { return @(@(PfJson item list --fence $fid) | Where-Object { $_ -and $_.fileName } | ForEach-Object { "$($_.fileName)" }) }
# Seconds until the fence lists (or no longer lists) the file; -1 when it did not within $sec.
function WaitListed($fid, $name, $want, $sec) {
  $sw = [Diagnostics.Stopwatch]::StartNew()
  while ($sw.Elapsed.TotalSeconds -lt $sec) {
    if ((@(FenceFiles $fid) -contains $name) -eq $want) { return [math]::Round($sw.Elapsed.TotalSeconds, 1) }
    Start-Sleep -Milliseconds 700
  }
  return -1
}
# The pointer from bare desktop onto the fence's empty lower part.
function PointerOnto($fid) {
  $wr = (FenceGet $fid).windowRect
  ParkMouse
  Start-Sleep -Milliseconds 400
  Glide ([int]($wr.x + $wr.w + 60)) ([int]($wr.y + $wr.h - 40)) ([int]($wr.x + $wr.w / 2)) ([int]($wr.y + $wr.h - 40))
}
# Asks the loop on the server: 'make dir/file', 'del dir/file', 'block 110'.
function Scanner($line) { Set-Content -LiteralPath "$Share\_req\$(Get-Random).req" -Value $line -Encoding ASCII }
function ServerUp() {
  $server = ($Share -replace '^\\\\', '').Split('\')[0]
  $c = New-Object Net.Sockets.TcpClient
  try { $ok = $c.ConnectAsync($server, 445).Wait(1500) -and $c.Connected } catch { $ok = $false }
  $c.Close()
  return $ok
}

Case 'setup: a folder on the share, shown in a fence'
cmd /c "net use $Share /user:$ShareUser $SharePw 2>&1" | Out-Null
$tag = Get-Random -Maximum 99999
$dir = "$Share\fb267-$tag"
New-Item -ItemType Directory -Force $dir | Out-Null
Set-Content -LiteralPath "$dir\old-1.txt" 'a'
Set-Content -LiteralPath "$dir\old-2.txt" 'b'
Check 'the share takes files' (Test-Path -LiteralPath "$dir\old-2.txt") "dir=$dir"
PfStart
ClearFences | Out-Null
$id = "$((PfJson fence create --portal $dir --title 'Scans' --rect '300,180,440,320').fence.id)"
Start-Sleep -Seconds 3
$first = @(FenceFiles $id)
Check 'the fence shows the two files of the folder' ($first.Count -eq 2 -and $first -contains 'old-1.txt') "files=$($first -join ', ') folder=$((FenceGet $id).portal.path)"
ParkMouse

Case 'A a file that comes while the pointer is elsewhere'
if ($Rec) { RecStart "fb267-$Rec" -X 280 -Y 160 -W 480 -H 360 -Fps 10; Start-Sleep -Milliseconds 400 }
RecM 'A file is scanned into the folder on the share'
Scanner "make fb267-$tag/scan-001.txt"
$a = WaitListed $id 'scan-001.txt' $true 80
Check 'A a new file on the share shows within a minute' ($a -ge 0) "listed after $a s (-1: not within 80 s); files=$(@(FenceFiles $id) -join ', ')"

Case 'B the pointer comes onto the fence'
# Right after a minute's read (or 80 s of waiting): the next one is most of a minute away. The
# pointer asks again once the last listing is 10 s old (Windows keeps a listing that long).
RecM 'Another file is scanned, then the pointer comes onto the fence'
Scanner "make fb267-$tag/scan-002.txt"
Start-Sleep -Seconds 11
PointerOnto $id
$b = WaitListed $id 'scan-002.txt' $true 6
Check 'B a new file shows as the pointer comes onto the fence' ($b -ge 0) "listed after $b s (-1: not within 6 s)"
ParkMouse
RecM 'A file is deleted on the share, then the pointer comes again'
Scanner "del fb267-$tag/old-1.txt"
Start-Sleep -Seconds 11
PointerOnto $id
$b2 = WaitListed $id 'old-1.txt' $false 6
Check 'B a file deleted on the share leaves as the pointer comes onto the fence' ($b2 -ge 0) "gone after $b2 s (-1: not within 6 s)"

Case 'E F5'
# The pointer stays on the fence (no new entry): only F5 asks.
$wr = (FenceGet $id).windowRect
[G]::Click([int]($wr.x + $wr.w / 2), [int]($wr.y + $wr.h - 40)); Start-Sleep -Milliseconds 400
RecM 'One more file is scanned, then F5'
Scanner "make fb267-$tag/scan-f5.txt"
Start-Sleep -Milliseconds 1500
[G]::Press(0x74)
$e = WaitListed $id 'scan-f5.txt' $true 6
Check 'E F5 shows a file that came a moment ago' ($e -ge 0) "listed after $e s (-1: not within 6 s)"
if ($Rec) { Start-Sleep -Seconds 2; RecStop }
ParkMouse

Case 'C a mapped drive letter'
cmd /c "net use Y: /delete /y 2>&1" | Out-Null
cmd /c "net use Y: $Share /user:$ShareUser $SharePw 2>&1" | Out-Null
New-Item -ItemType Directory -Force "Y:\fb267-$tag-y" | Out-Null
Set-Content -LiteralPath "Y:\fb267-$tag-y\y-old.txt" 'a'
$idy = "$((PfJson fence create --portal "Y:\fb267-$tag-y" --title 'ScansY' --rect '800,180,440,320').fence.id)"
# Windows keeps the listing the new fence just made for 10 s: the file comes after that.
Start-Sleep -Seconds 11
Scanner "make fb267-$tag-y/y-new.txt"
Start-Sleep -Milliseconds 1500
PointerOnto $idy
$c = WaitListed $idy 'y-new.txt' $true 6
Check 'C a fence made for a folder on a mapped drive shows a new file as the pointer comes' ($c -ge 0) "listed after $c s; folder=$((FenceGet $idy).portal.path)"
ParkMouse

Case 'D the log names the place and the reason'
$log = @(Get-Content (PfLogPath) -Encoding UTF8)
$placed = @($log | Where-Object { $_ -match 'portal refreshed' -and $_ -match 'place="?(unc|network)' })
Check 'D "portal refreshed" names the place' ($placed.Count -ge 1) "lines=$($placed.Count) last=$($placed | Select-Object -Last 1)"
$asked = @($log | Where-Object { $_ -match 'folder on a share is read again' })
Check 'D the listings say what asked: the minute, the pointer and F5' ((@($asked | Where-Object { $_ -match 'by="?minute' }).Count -ge 1) -and (@($asked | Where-Object { $_ -match 'by="?pointer' }).Count -ge 1) -and (@($asked | Where-Object { $_ -match 'by="?f5' }).Count -ge 1)) "lines=$($asked.Count) last=$($asked | Select-Object -Last 1)"
$failed = @($log | Where-Object { $_ -match 'ReadDirectoryChangesW failed|portal watcher failed|folder on a share has no watch' })
if (-not $Refuse) { Check 'D the watcher on the share ran all along (it only never reported: the case of the report)' ($failed.Count -eq 0) "lines=$($failed -join ' / ')" }

Case 'S a subfolder shown in the fence is deleted'
# The listing of a folder on a share is made away from the UI thread: the fence still goes back
# to its own folder when the subfolder it shows is gone, as a fence on a local folder does.
New-Item -ItemType Directory -Force "$dir\sub" | Out-Null
Set-Content -LiteralPath "$dir\sub\in-sub.txt" 'c'
Pf fence open-folder $id sub | Out-Null
Start-Sleep -Milliseconds 1500
$inSub = @(FenceFiles $id)
Check 'S the fence shows the subfolder' ($inSub -contains 'in-sub.txt' -and "$((FenceGet $id).portal.current)" -match 'sub$') "files=$($inSub -join ', ') shows=$((FenceGet $id).portal.current)"
Remove-Item -LiteralPath "$dir\sub" -Recurse -Force
$s = WaitListed $id 'old-2.txt' $true 80
Check 'S the subfolder is deleted: the fence shows its own folder again' ($s -ge 0 -and -not (FenceGet $id).portal.current) "after $s s (-1: not within 80 s); files=$(@(FenceFiles $id) -join ', ') shows=$((FenceGet $id).portal.current)"
# The same in a folder on the box's own disk, where the folder is read on the UI thread.
$loc = "C:\pf\run\fb267-local"
New-Item -ItemType Directory -Force "$loc\sub" | Out-Null
Set-Content -LiteralPath "$loc\top.txt" 'a'
Set-Content -LiteralPath "$loc\sub\in-sub.txt" 'c'
$idl = "$((PfJson fence create --portal $loc --title 'Local' --rect '300,520,440,200').fence.id)"
Start-Sleep -Seconds 1
Pf fence open-folder $idl sub | Out-Null
Start-Sleep -Milliseconds 1500
$inSubL = @(FenceFiles $idl)
Remove-Item -LiteralPath "$loc\sub" -Recurse -Force
$sl = WaitListed $idl 'top.txt' $true 80
Check 'S a local subfolder is deleted: the fence shows its own folder again' ($inSubL -contains 'in-sub.txt' -and $sl -ge 0 -and -not (FenceGet $idl).portal.current) "in the subfolder: $($inSubL -join ', '); back after $sl s (-1: not within 80 s); shows=$((FenceGet $idl).portal.current)"
Pf fence delete $idl | Out-Null

if ($Start) {
  Case 'T the server is not there when PecoFence starts'
  # Beside the two fences on the share: a fence on a folder of this box.
  $here = "C:\pf\run\fb267-here"
  New-Item -ItemType Directory -Force $here | Out-Null
  Set-Content -LiteralPath "$here\here.txt" 'a'
  $idh = "$((PfJson fence create --portal $here --title 'Here' --rect '300,520,440,200').fence.id)"
  Start-Sleep -Seconds 2
  # First a start while the server answers: the folders on the share are in their fences.
  PfStart
  $t1 = WaitListed $id 'old-2.txt' $true 10
  $y1 = @(FenceFiles $idy)
  Check 'T started while the server answers: the fences on the share show their files' ($t1 -ge 0 -and $y1 -contains 'y-old.txt') "listed $t1 s after PfStart came back (-1: not within 10 s); mapped drive: $($y1 -join ', ')"
  # A fence on a share that is not listed a second after the start says 正在读取… ("Loading…"),
  # and the log says so: with the server there no fence came to say it.
  $said1 = @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match 'their fences say that they are read' })
  Check 'T started while the server answers: no fence said that it is being read' ($said1.Count -eq 0) "log lines=$($said1.Count)"
  $wrT = (FenceGet $id).windowRect
  function ShareFenceText($name) { return (OcrText ([int]$wrT.x) ([int]$wrT.y) ([int]$wrT.w) ([int]$wrT.h) $name) -replace '\s+', ' ' }
  # The first reading loads Windows' text recognition, which takes a second or two.
  $listedText = ShareFenceText 'T-share-fence-listed'
  PfQuit
  ParkMouse
  Scanner 'die 150'
  for ($k = 0; $k -lt 40 -and (ServerUp); $k++) { Start-Sleep -Seconds 1 }
  Check 'T the server is cut off' (-not (ServerUp)) "waited $k s"
  # As PfStart starts it (which waits and then asks the program for its language), timed.
  New-Item -ItemType Directory -Force "$PfRun\logs" | Out-Null
  $n = @(Get-ChildItem "$PfRun\logs\app-*.log" -ErrorAction SilentlyContinue).Count + 1
  Copy-Item (PfLogPath) "$PfRun\logs\app-$n.log"
  $sw = [Diagnostics.Stopwatch]::StartNew()
  Start-Process "$PfApp\pecofence.exe" -ArgumentList '--portable', '--test-script', "$PfRun\script.txt" -WorkingDirectory $PfApp
  $shownWin = WaitWin 'PecoFence.Fence' 150
  $shown = [math]::Round($sw.Elapsed.TotalSeconds, 1)
  $fw = WaitWin 'PecoFence.Control' 20 -Hidden
  # Once the fence has faded in, and before the second is over.
  $wait = 600 - $sw.ElapsedMilliseconds
  if ($wait -gt 0) { Start-Sleep -Milliseconds $wait }
  $earlyAt = [math]::Round($sw.Elapsed.TotalSeconds, 1)
  $early = ShareFenceText 'T-share-fence-early'
  $wait = 2000 - $sw.ElapsedMilliseconds
  if ($wait -gt 0) { Start-Sleep -Milliseconds $wait }
  $at2At = [math]::Round($sw.Elapsed.TotalSeconds, 1)
  $at2 = ShareFenceText 'T-share-fence-2s'
  Shot 'T-started-without-the-server'
  # One ask waits 20 s at most: the log's longest message says how long the thread really stood.
  $ping = [Th]::MaxPing($fw, 80000)
  $tlog = @(Get-Content (PfLogPath) -Encoding UTF8)
  $slow = 0
  $tlog | ForEach-Object { if ($_ -match 'slow message ms=([\d.]+)') { $slow = [math]::Max($slow, [double]$Matches[1]) } }
  $done = @($tlog | Where-Object { $_ -match 'startup done' }) | Select-Object -Last 1
  $doneMs = if ("$done" -match 'startup done ms=(\d+)') { [int]$Matches[1] } else { -1 }
  Check 'T the fences show within 5 s of the start' ($shownWin -ne [IntPtr]::Zero -and $shown -lt 5) "first fence $shown s after the start (150: none); log: startup done ms=$doneMs"
  Check 'T PecoFence answers within 0.3 s while the share does not' ($ping -lt 300 -and $slow -lt 300) "longest answer $ping ms in the 80 s after the fences showed (one ask waits 20000 at most); longest message of the UI thread in the log $slow ms"
  $hereFiles = @(FenceFiles $idh)
  Check 'T the fence on a folder of this box shows its file' ($hereFiles -contains 'here.txt') "files=$($hereFiles -join ', ')"
  Check 'T in the first second the fence on the share says nothing' ($earlyAt -lt 1 -and $early -match 'Scans' -and $early -notmatch 'Loading|empty|found') "text in the fence $earlyAt s after the start: '$early'"
  Check 'T 2 s after the start the fence on the share says that it is being read' ($at2 -match 'Loading') "text in the fence $at2At s after the start: '$at2'"
  $gaveUp = ShareFenceText 'T-share-fence-gave-up'
  Check 'T when the network gave up the fence says that the folder cannot be found' ($gaveUp -match 'cannot be found' -and $gaveUp -notmatch 'Loading') "text in the fence after the 80 s: '$gaveUp'"
  for ($k = 0; $k -lt 120 -and -not (ServerUp); $k++) { Start-Sleep -Seconds 1 }
  Check 'T the server is back' (ServerUp) "waited $k s"
  $t = WaitListed $id 'old-2.txt' $true 200
  Check 'T back on the network, the fence on the share shows its files' ($t -ge 0) "listed after $t s; files=$(@(FenceFiles $id) -join ', ')"
  Start-Sleep -Milliseconds 800
  $filled = ShareFenceText 'T-share-fence-filled'
  Check 'T with the files there the fence no longer says that it is being read' ($filled -notmatch 'Loading|cannot be found') "text in the fence: '$filled'"
  Shot 'T-server-back'
}

if ($Block) {
  Case 'F the server stops answering: the fences go on'
  $fw = [G]::FindWindowW('PecoFence.Control', [NullString]::Value)
  Scanner 'block 110'
  for ($k = 0; $k -lt 40 -and (ServerUp); $k++) { Start-Sleep -Seconds 1 }
  Check 'F the server is cut off' (-not (ServerUp)) "waited $k s"
  PointerOnto $id
  # The pointer's read and the minute's read are both under way in these 75 s.
  $ping = [Th]::MaxPing($fw, 75000)
  Check 'F PecoFence answers within 0.3 s while the share does not' ($ping -lt 300) "longest answer $ping ms in 75 s"
  $busy = @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match 'folder on a share is still being read' })
  Check 'F a read that has not come back is not started a second time' ($busy.Count -ge 1) "lines=$($busy.Count)"
  for ($k = 0; $k -lt 60 -and -not (ServerUp); $k++) { Start-Sleep -Seconds 1 }
  Check 'F the server is back' (ServerUp) "waited $k s"
  # The connection to the share was cut: the request gets through once Windows has made a new one.
  for ($k = 0; $k -lt 60; $k++) {
    try { Set-Content -LiteralPath "$Share\_req\$(Get-Random).req" -Value "make fb267-$tag/scan-003.txt" -Encoding ASCII -ErrorAction Stop; break } catch { Start-Sleep -Seconds 1 }
  }
  $f = WaitListed $id 'scan-003.txt' $true 150
  Check 'F back on the network, a new file shows again' ($f -ge 0) "listed after $f s"
}

if ($Die) {
  Case 'G the server closes its connections and stops answering: the fences go on'
  $fw = [G]::FindWindowW('PecoFence.Control', [NullString]::Value)
  function WatchEnded() { return @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match 'ReadDirectoryChangesW failed; watcher exiting' }).Count }
  ParkMouse
  $ended = WatchEnded
  $from = @(Get-Content (PfLogPath) -Encoding UTF8).Count
  Scanner 'die 110'
  for ($k = 0; $k -lt 40 -and (ServerUp); $k++) { Start-Sleep -Seconds 1 }
  Check 'G the server is cut off' (-not (ServerUp)) "waited $k s"
  # One ask waits 20 s at most: the log's longest message says how long the thread really stood.
  $ping = [Th]::MaxPing($fw, 100000)
  $slow = 0
  @(Get-Content (PfLogPath) -Encoding UTF8 | Select-Object -Skip $from) | ForEach-Object { if ($_ -match 'slow message ms=([\d.]+)') { $slow = [math]::Max($slow, [double]$Matches[1]) } }
  Check 'G Windows said that the watch on the share ended' ((WatchEnded) -gt $ended) "lines before $ended, now $(WatchEnded)"
  Check 'G PecoFence answers within 0.3 s while the share does not' ($ping -lt 300 -and $slow -lt 300) "longest answer $ping ms in 100 s (one ask waits 20000 at most); longest message of the UI thread in the log $slow ms"
  $off = @(Get-Content (PfLogPath) -Encoding UTF8 | Select-Object -Skip $from | Where-Object { $_ -match 'folder on a share is read again' -and $_ -match 'by="?all' })
  Check 'G the folders on the share were read away from the UI thread after the watch ended' ($off.Count -ge 1) "lines=$($off.Count) last=$($off | Select-Object -Last 1)"
  for ($k = 0; $k -lt 60 -and -not (ServerUp); $k++) { Start-Sleep -Seconds 1 }
  Check 'G the server is back' (ServerUp) "waited $k s"
  $back = @(Get-Content (PfLogPath) -Encoding UTF8).Count
  for ($k = 0; $k -lt 60; $k++) {
    try { Set-Content -LiteralPath "$Share\_req\$(Get-Random).req" -Value "make fb267-$tag/scan-004.txt" -Encoding ASCII -ErrorAction Stop; break } catch { Start-Sleep -Seconds 1 }
  }
  $g = WaitListed $id 'scan-004.txt' $true 200
  Check 'G back on the network, a new file shows again' ($g -ge 0) "listed after $g s"
  # The tries of the watch had come to wait two minutes or more: the folder that is back gets
  # its watch at once, and a file that comes then shows without waiting for the minute.
  Start-Sleep -Seconds 3
  $since = @(Get-Content (PfLogPath) -Encoding UTF8 | Select-Object -Skip $back)
  $again = @($since | Where-Object { $_ -match 'folder on a share is read again' -and $_ -match 'by="?watch' })
  $refused = @($since | Where-Object { $_ -match 'folder on a share has no watch' })
  Check 'G the folder that is back is watched again at once' ($again.Count -ge 1 -and $refused.Count -eq 0) "watch asked $($again.Count) times, refused $($refused.Count) times; $(@($since | Where-Object { $_ -match 'folder on a share is back' }) | Select-Object -Last 1)"
}

if ($Refuse) {
  Case 'H the server refuses watches: the watch is tried later and later'
  function WatchTries() { return @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match 'ReadDirectoryChangesW failed; watcher exiting' -and $_ -match "fb267-$tag " }).Count }
  ParkMouse
  $t0 = WatchTries
  Check 'H the share refused the watch of the fence' ($t0 -ge 1) "tries so far $t0"
  # Three of the minute's passes. The last try was at F5 (part E, the user asked): the next comes
  # two minutes after it, the one after that four minutes later.
  Start-Sleep -Seconds 190
  $t1 = WatchTries
  Check 'H the watch was tried at most twice in three minutes (before: every minute)' (($t1 - $t0) -le 2) "tries in 190 s: $($t1 - $t0)"
  $later = @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match 'folder on a share has no watch' })
  Check 'H the log says when the watch is tried again' ($later.Count -ge 1) "lines=$($later.Count) last=$($later | Select-Object -Last 1)"
  Scanner "make fb267-$tag/scan-005.txt"
  $h = WaitListed $id 'scan-005.txt' $true 80
  Check 'H a new file still shows within a minute' ($h -ge 0) "listed after $h s (-1: not within 80 s)"
}

Case 'cleanup'
PfQuit
Remove-Item -LiteralPath $dir -Recurse -Force -ErrorAction SilentlyContinue
Remove-Item -LiteralPath "Y:\fb267-$tag-y" -Recurse -Force -ErrorAction SilentlyContinue
cmd /c "net use Y: /delete /y 2>&1" | Out-Null
cmd /c "net use $Share /delete /y 2>&1" | Out-Null
Check 'the test folders are gone from the share' (-not (Test-Path -LiteralPath $dir)) "dir=$dir"
