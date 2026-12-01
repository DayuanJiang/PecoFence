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
# block <seconds> (the server stops answering: iptables drops port 445 for that long):
#   cd /srv/quiet; mkdir -p _req; chmod 777 _req
#   while :; do for r in _req/*.req; do [ -f "$r" ] || continue; read -r verb arg < "$r"; rm -f "$r"; arg=${arg%$'\r'}
#     case "$verb" in make) echo scan > "$arg";; del) rm -f "$arg";;
#       block) iptables -I INPUT -p tcp --dport 445 -j DROP; sleep "$arg"; iptables -D INPUT -p tcp --dport 445 -j DROP;; esac
#   done; sleep 0.3; done
#   run.sh --var 'Share=\\172.31.47.1\quiet' --var ShareUser=scan --var SharePw=... tests/fb267-share-no-notices.ps1
# Part F (--var Block=1, three minutes more): the server stops answering for a while.
# --var Rec=before / after records parts A, B and E for the before / after animation.
if (-not (Get-Variable Share -ErrorAction SilentlyContinue)) { $Share = '' }
if (-not (Get-Variable ShareUser -ErrorAction SilentlyContinue)) { $ShareUser = '' }
if (-not (Get-Variable SharePw -ErrorAction SilentlyContinue)) { $SharePw = '' }
if (-not (Get-Variable Block -ErrorAction SilentlyContinue)) { $Block = '' }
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
$failed = @($log | Where-Object { $_ -match 'ReadDirectoryChangesW failed|portal watcher failed' })
Check 'D the watcher on the share ran all along (it only never reported: the case of the report)' ($failed.Count -eq 0) "lines=$($failed -join ' / ')"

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

Case 'cleanup'
PfQuit
Remove-Item -LiteralPath $dir -Recurse -Force -ErrorAction SilentlyContinue
Remove-Item -LiteralPath "Y:\fb267-$tag-y" -Recurse -Force -ErrorAction SilentlyContinue
cmd /c "net use Y: /delete /y 2>&1" | Out-Null
cmd /c "net use $Share /delete /y 2>&1" | Out-Null
Check 'the test folders are gone from the share' (-not (Test-Path -LiteralPath $dir)) "dir=$dir"
