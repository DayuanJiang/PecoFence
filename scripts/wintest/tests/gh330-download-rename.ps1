# GitHub #330: a file that a browser downloads onto the desktop is filed by the rules when it is
# done. A browser writes the download under a temporary name and renames it at the end; the steps
# make the same files in the same order as Chrome 159, Edge 158, Yandex Browser 26.11 and
# Firefox 162 did on a test box (2026-12-14, a FileSystemWatcher beside each real download):
#   Chrome          <guid>.tmp, 0.15 s later renamed to "Unconfirmed 352014.crdownload", at the end
#                   renamed to the file's name, which is written once more (the mark of the web)
#   Edge            <guid>.tmp, then "name.pdf.crdownload", then the name
#   Yandex Browser  <guid>.tmp, then "Unconfirmed 82135.~", then the name
#   Firefox         "qfELOZud.pdf.part" beside the empty file of the final name; at the end the
#                   empty file is deleted and the .part renamed to its name
# On 0.5.6 the two Yandex cases fail: "Unconfirmed 82135.~" was filed as a finished file (no rule
# matched, 「桌面」) and the rename kept it there. Then the renames that are no download: a file put
# into a fence by hand and one renamed in PecoFence keep their fence. Last, the renames to another
# extension that another program makes: a file the rules filed, a download under a temporary name
# PecoFence does not know, and a .tmp that lasted more than a minute go to the fence the rule for
# the new name names (on 0.5.6 they stayed where the old name had been put).
# GitHub #404: a file made a moment ago gets its first real name: the rules see that one too.
# --var Any=0 expects what the builds before that change did (the first of the three stays, the
# other two are not run).

if (-not $Any) { $Any = '1' }
function Desk($n) { return (Join-Path $PfDesk $n) }
function Empty($n) { [IO.File]::WriteAllBytes((Desk $n), (New-Object byte[] 0)) }
# The download's bytes arrive for $ms through one open handle, as a browser writes them.
function Grow($n, [int]$ms) {
  $fs = New-Object IO.FileStream((Desk $n), [IO.FileMode]::Append, [IO.FileAccess]::Write, ([IO.FileShare]'ReadWrite, Delete'))
  try {
    $b = New-Object byte[] 4096; $end = (Get-Date).AddMilliseconds($ms)
    do { $fs.Write($b, 0, 4096); $fs.Flush(); Start-Sleep -Milliseconds 250 } while ((Get-Date) -lt $end)
  } finally { $fs.Close() }
}
function Mark($n) { Set-Content -LiteralPath (Desk $n) -Stream Zone.Identifier -Value '[ZoneTransfer]', 'ZoneId=3' }
# Where PecoFence shows a desktop file: a fence's title, or 'in no fence' (item list leaves such
# a file out, as it leaves out a file that is not there).
function Where330($n) {
  $it = @(PfJson item list) | Where-Object { $_ -and $_.fileName -eq $n } | Select-Object -First 1
  if (-not $it -or -not $it.fenceTitle) { return 'in no fence' }
  return "$($it.fenceTitle)"
}
function Lands($n, $want, $sec = 10) {
  for ($k = 0; $k -lt $sec * 2; $k++) { $w = Where330 $n; if ($w -eq $want) { return $w }; Start-Sleep -Milliseconds 500 }
  return $w
}
# A download as Chrome, Edge and Yandex Browser make it, 3 s long, with a look at its middle.
function Download330($who, $flight, $done) {
  trap { PfTrap $_; continue }
  Case "a download as $who makes it"
  $tmp = "$([guid]::NewGuid()).tmp"
  Empty $tmp; Start-Sleep -Milliseconds 150
  [IO.File]::Move((Desk $tmp), (Desk $flight))
  Grow $flight 1500
  $mid = Where330 $flight
  Check 'the download in flight stands in no fence' ($mid -eq 'in no fence' -and (Test-Path -LiteralPath (Desk $flight))) "'$flight' is: $mid"
  Grow $flight 1500
  [IO.File]::Move((Desk $flight), (Desk $done))
  Start-Sleep -Milliseconds 80
  Mark $done
  $end = Lands $done 'Docs330'
  Check "the finished file is in the rule's fence" ($end -eq 'Docs330') "'$done' is: $end"
}

Case 'setup'
CloseWindows
Get-ChildItem -LiteralPath $PfDesk | Where-Object { $_.Name -match '^gh330-|^Unconfirmed |\.part$|\.~$' } | Remove-Item -Force -ErrorAction SilentlyContinue
PfStart
Pf fence create --title Docs330 --rect '40,560,300,200' | Out-Null
Pf fence create --title Hand330 --rect '360,560,300,200' | Out-Null
Pf rule add --name PDF330 --ext pdf --to Docs330 --index 0 | Out-Null
Start-Sleep -Seconds 2
$docs = Rules | Where-Object { ($_.allOf | ConvertTo-Json -Depth 5 -Compress) -match 'documents' } | Select-Object -First 1
$first = @(Rules)[0]
Check 'the rule for .pdf comes first and the first-run rule for documents is there' ($first.name -eq 'PDF330' -and $first.targetTitle -eq 'Docs330' -and $docs) "first='$($first.name)' to '$($first.targetTitle)'; documents go to '$($docs.targetTitle)'"

Download330 'Chrome' 'Unconfirmed 330101.crdownload' 'gh330-chrome.pdf'
Download330 'Edge' 'gh330-edge.pdf.crdownload' 'gh330-edge.pdf'
Download330 'Yandex Browser' 'Unconfirmed 330103.~' 'gh330-yandex.pdf'
Download330 'Yandex Browser in Russian' 'Не подтверждено 330104.~' 'gh330-yandex-ru.pdf'

Case 'a download that is done at once (Yandex Browser)'
$tmp = "$([guid]::NewGuid()).tmp"
Empty $tmp
[IO.File]::Move((Desk $tmp), (Desk 'Unconfirmed 330105.~'))
[IO.File]::WriteAllBytes((Desk 'Unconfirmed 330105.~'), (New-Object byte[] 4096))
[IO.File]::Move((Desk 'Unconfirmed 330105.~'), (Desk 'gh330-quick.pdf'))
Mark 'gh330-quick.pdf'
$end = Lands 'gh330-quick.pdf' 'Docs330'
Check "the finished file is in the rule's fence" ($end -eq 'Docs330') "'gh330-quick.pdf' is: $end"

Case 'a download as Firefox makes it'
Empty 'qfELOZud.pdf'; [IO.File]::Delete((Desk 'qfELOZud.pdf'))
Empty 'qfELOZud.pdf.part'
Empty 'gh330-firefox.pdf'
Grow 'qfELOZud.pdf.part' 1500
$mid = Where330 'qfELOZud.pdf.part'
Check 'the download in flight stands in no fence' ($mid -eq 'in no fence') "'qfELOZud.pdf.part' is: $mid; the empty file of the final name is: $(Where330 'gh330-firefox.pdf')"
Grow 'qfELOZud.pdf.part' 1500
[IO.File]::Delete((Desk 'gh330-firefox.pdf')); [IO.File]::Move((Desk 'qfELOZud.pdf.part'), (Desk 'gh330-firefox.pdf'))
Mark 'gh330-firefox.pdf'
Start-Sleep -Seconds 2
$end = Lands 'gh330-firefox.pdf' 'Docs330'
Check "the finished file is in the rule's fence" ($end -eq 'Docs330') "'gh330-firefox.pdf' is: $end"

Case 'a rename that is no download keeps the fence'
$docsTitle = "$($docs.targetTitle)"
# (gh330-inside.txt is an hour old: a file made a moment ago gets its first real name, see GitHub #404 below.)
function OldOnDesk($p) { (Get-Item -LiteralPath $p).CreationTime = (Get-Date).AddHours(-1); Move-Item -LiteralPath $p $PfDesk }
Set-Content "$PfDocs\gh330-inside.txt" 'an hour old' -Encoding ASCII; OldOnDesk "$PfDocs\gh330-inside.txt"
foreach ($n in 'gh330-mine.txt', 'gh330-rule.txt') { DeskFile $n | Out-Null }
Check 'three text files are filed by the first-run rule' ((Lands 'gh330-mine.txt' $docsTitle) -eq $docsTitle -and (Lands 'gh330-inside.txt' $docsTitle) -eq $docsTitle -and (Lands 'gh330-rule.txt' $docsTitle) -eq $docsTitle) "mine: $(Where330 'gh330-mine.txt'); inside: $(Where330 'gh330-inside.txt'); rule: $(Where330 'gh330-rule.txt')"
Pf item move (Desk 'gh330-mine.txt') --to Hand330 | Out-Null
Check 'one of them is moved into another fence by hand' ((Lands 'gh330-mine.txt' 'Hand330') -eq 'Hand330') "is: $(Where330 'gh330-mine.txt')"
# As File Explorer or any other program renames a file: on the disk, not through PecoFence.
Rename-Item -LiteralPath (Desk 'gh330-mine.txt') -NewName 'gh330-mine.pdf'
Start-Sleep -Seconds 3
Check 'renamed to .pdf outside PecoFence, the file put there by hand stays' ((Where330 'gh330-mine.pdf') -eq 'Hand330') "'gh330-mine.pdf' is: $(Where330 'gh330-mine.pdf')"
Pf item rename (Desk 'gh330-inside.txt') 'gh330-inside.pdf' --keep-ext false | Out-Null
Start-Sleep -Seconds 3
Check 'renamed to .pdf in PecoFence, a file stays in its fence' ((Where330 'gh330-inside.pdf') -eq $docsTitle) "'gh330-inside.pdf' is: $(Where330 'gh330-inside.pdf')"
Rename-Item -LiteralPath (Desk 'gh330-rule.txt') -NewName 'gh330-rule.pdf'
Start-Sleep -Seconds 3
$want = $docsTitle; if ($Any -eq '1') { $want = 'Docs330' }
Check "renamed to .pdf outside PecoFence, the file the rules filed is in '$want'" ((Where330 'gh330-rule.pdf') -eq $want) "'gh330-rule.pdf' is: $(Where330 'gh330-rule.pdf')"

function AnyRename330() {
  trap { PfTrap $_; continue }
  Case 'a temporary name PecoFence does not know'
  Empty 'gh330-other.pdf.fdmdownload'
  Grow 'gh330-other.pdf.fdmdownload' 3000
  Log "the download in flight 'gh330-other.pdf.fdmdownload' is: $(Where330 'gh330-other.pdf.fdmdownload')"
  [IO.File]::Move((Desk 'gh330-other.pdf.fdmdownload'), (Desk 'gh330-other.pdf'))
  $end = Lands 'gh330-other.pdf' 'Docs330'
  Check "the finished file is in the rule's fence" ($end -eq 'Docs330') "'gh330-other.pdf' is: $end"
  Case 'a .tmp that lasted more than a minute'
  Empty 'gh330-slow.tmp'
  Grow 'gh330-slow.tmp' 70000
  Log "after 70 s 'gh330-slow.tmp' is: $(Where330 'gh330-slow.tmp')"
  [IO.File]::Move((Desk 'gh330-slow.tmp'), (Desk 'gh330-slow.pdf'))
  $end = Lands 'gh330-slow.pdf' 'Docs330'
  Check "the finished file is in the rule's fence" ($end -eq 'Docs330') "'gh330-slow.pdf' is: $end"
}
if ($Any -eq '1') { AnyRename330 }

Case 'the first real name of a new file (GitHub #404)'
# 「新建文件夹」 goes where a folder of that name goes; the name typed next brings the rule for it,
# whether PecoFence (the name box goes the way of item rename) or another program renames it.
Pf rule add --name AA404 --name-contains AA404 --to Hand330 --index 0 | Out-Null
$was = @{}
foreach ($n in 'gh330-new 1', 'gh330-new 2', 'gh330-new 3') { New-Item -ItemType Directory (Desk $n) | Out-Null }
New-Item -ItemType Directory "$PfDocs\gh330-new 4" | Out-Null; OldOnDesk "$PfDocs\gh330-new 4"
DeskFile 'gh330-new 5.txt' | Out-Null
Start-Sleep -Seconds 3
foreach ($n in 'gh330-new 1', 'gh330-new 2', 'gh330-new 3', 'gh330-new 4') { $was[$n] = Where330 $n }
Check 'four new folders stand where a folder of that name goes' (@($was.Values | Where-Object { $_ -in 'in no fence', 'Hand330' }).Count -eq 0) "$(($was.Values | Sort-Object -Unique) -join ', ')"
Pf item rename (Desk 'gh330-new 1') 'gh330 AA404 one' | Out-Null
$end = Lands 'gh330 AA404 one' 'Hand330'
Check "named in PecoFence, it is in the fence of the rule for its name" ($end -eq 'Hand330') "is: $end"
Rename-Item -LiteralPath (Desk 'gh330-new 2') -NewName 'gh330 AA404 two'
$end = Lands 'gh330 AA404 two' 'Hand330'
Check 'named by another program, too' ($end -eq 'Hand330') "is: $end"
Pf item rename (Desk 'gh330-new 3') 'gh330 other' | Out-Null
Rename-Item -LiteralPath (Desk 'gh330-new 4') -NewName 'gh330 AA404 old'
$end = Lands 'gh330 AA404 old' 'Hand330'
Check 'a folder an hour old goes by the rule for its new name as well' ($end -eq 'Hand330') "is: $end"
Check 'a name no rule asks for changes nothing' ((Where330 'gh330 other') -eq $was['gh330-new 3']) "is: $(Where330 'gh330 other')"
Pf item rename (Desk 'gh330-new 5.txt') 'gh330-new 5.pdf' --keep-ext false | Out-Null
$end = Lands 'gh330-new 5.pdf' 'Docs330'
Check 'a new file that gets another extension in PecoFence goes by the rule for it' ($end -eq 'Docs330') "is: $end"

Case 'end'
Check 'no error in the log' (@(PfLogErrors).Count -eq 0) "$(@(PfLogErrors) | Select-Object -First 2)"
PfQuit
