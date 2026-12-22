# The rule condition 「从网上下载的文件」 (linux.do 3135080, post 42): files a browser saved to the
# desktop go to one fence, and what the user makes, copies or unpacks follows the other rules. Told
# by Windows' mark of a file from the internet (the Zone.Identifier stream, zone 3 or 4) and by the
# file's times: a copy and an unpacked file have the original's last write, before they were made.
# The browsers' temporary names and the moment of the mark are the ones gh330-download-rename.ps1
# has from real downloads.
#   --var Part=O  what a build without the condition makes of a config.json that has it (--bin)

if (-not $Part) { $Part = 'A' }
function Desk($n) { return (Join-Path $PfDesk $n) }
function Bytes($p, [int]$n = 4096) { [IO.File]::WriteAllBytes($p, (New-Object byte[] $n)) }
function Mark($p, $zone = 3) { Set-Content -LiteralPath $p -Stream Zone.Identifier -Value '[ZoneTransfer]', "ZoneId=$zone", 'HostUrl=https://example.com/a' }
function Grow($p, [int]$ms) {
  $fs = New-Object IO.FileStream($p, [IO.FileMode]::Append, [IO.FileAccess]::Write, ([IO.FileShare]'ReadWrite, Delete'))
  try { $b = New-Object byte[] 4096; $end = (Get-Date).AddMilliseconds($ms); do { $fs.Write($b, 0, 4096); $fs.Flush(); Start-Sleep -Milliseconds 250 } while ((Get-Date) -lt $end) } finally { $fs.Close() }
}
function WhereIs($n) {
  $it = @(PfJson item list) | Where-Object { $_ -and $_.fileName -eq $n } | Select-Object -First 1
  if (-not $it -or -not $it.fenceTitle) { return 'in no fence' }
  return "$($it.fenceTitle)"
}
function Lands($n, $want, $sec = 10) {
  for ($k = 0; $k -lt $sec * 2; $k++) { $w = WhereIs $n; if ($w -eq $want) { return $w }; Start-Sleep -Milliseconds 500 }
  return $w
}
$WdDir = "$PfRun\elsewhere"; New-Item -ItemType Directory -Force $WdDir | Out-Null
Get-ChildItem -LiteralPath $PfDesk | Where-Object { $_.Name -match '^wd-' } | ForEach-Object { if ($_.PSIsContainer) { [IO.Directory]::Delete($_.FullName, $true) } else { [IO.File]::Delete($_.FullName) } }
CloseWindows

if ($Part -eq 'A') {
Case 'setup'
PfStart
Bytes (Desk 'wd-before.pdf'); Mark (Desk 'wd-before.pdf')
Pf fence create --title 下载 --rect '40,560,300,200' | Out-Null
Pf fence create --title 手放 --rect '360,560,300,200' | Out-Null
$docs = (Rules | Where-Object { ($_.allOf | ConvertTo-Json -Depth 5 -Compress) -match 'documents' } | Select-Object -First 1).targetTitle
Check 'before the rule, a marked file goes by its type' ((Lands 'wd-before.pdf' $docs) -eq $docs) "is in: $(WhereIs 'wd-before.pdf')"
$out = Pf rule add --name 下载 --from-web --to 下载 --index 0
$r = @(Rules)[0]
Check 'the rule is added from the command line' ($r.name -eq '下载' -and $r.allOf[0].cond -eq 'fromWeb' -and @($r.allOf).Count -eq 1) "$out $($r.allOf | ConvertTo-Json -Compress)"

Case 'downloads'
foreach ($d in @(@{ who = 'Chrome'; flight = 'Unconfirmed 420101.crdownload'; done = 'wd-chrome.pdf' }, @{ who = 'Edge'; flight = 'wd-edge.zip.crdownload'; done = 'wd-edge.zip' }, @{ who = 'Yandex Browser'; flight = 'Unconfirmed 420103.~'; done = 'wd-yandex.png' })) {
  $tmp = Desk "$([guid]::NewGuid()).tmp"
  Bytes $tmp 0; Start-Sleep -Milliseconds 150
  [IO.File]::Move($tmp, (Desk $d.flight)); Grow (Desk $d.flight) 2000
  [IO.File]::Move((Desk $d.flight), (Desk $d.done)); Start-Sleep -Milliseconds 80
  Mark (Desk $d.done)
  $w = Lands $d.done '下载'
  Check "a download as $($d.who) makes it is in 下载" ($w -eq '下载') "$($d.done) is in: $w"
}
Bytes (Desk 'wd-firefox.pdf') 0; Bytes (Desk 'qfELOZud.pdf.part') 0
Grow (Desk 'qfELOZud.pdf.part') 2000
[IO.File]::Delete((Desk 'wd-firefox.pdf')); [IO.File]::Move((Desk 'qfELOZud.pdf.part'), (Desk 'wd-firefox.pdf')); Mark (Desk 'wd-firefox.pdf')
$w = Lands 'wd-firefox.pdf' '下载'
Check 'a download as Firefox makes it is in 下载' ($w -eq '下载') "is in: $w"
Bytes (Desk 'wd-late.pdf')
$first = Lands 'wd-late.pdf' $docs
Start-Sleep -Seconds 4
Mark (Desk 'wd-late.pdf')
$w = Lands 'wd-late.pdf' '下载'
Check 'a mark that comes 4 s after the file still brings it into 下载' ($first -eq $docs -and $w -eq '下载') "first: $first; then: $w"
Bytes (Desk 'wd-hand.pdf'); Lands 'wd-hand.pdf' $docs | Out-Null
Pf item move (Desk 'wd-hand.pdf') --to 手放 | Out-Null
Mark (Desk 'wd-hand.pdf'); Start-Sleep -Seconds 4
Check 'a file moved by hand before its mark came stays where it was put' ((WhereIs 'wd-hand.pdf') -eq '手放') "is in: $(WhereIs 'wd-hand.pdf')"

Case 'no downloads'
Bytes (Desk 'wd-made.pdf')
Check 'a file the user makes goes by its type' ((Lands 'wd-made.pdf' $docs) -eq $docs) "is in: $(WhereIs 'wd-made.pdf')"
$src = "$WdDir\wd-copy.pdf"; Bytes $src; Mark $src; (Get-Item -LiteralPath $src).LastWriteTime = (Get-Date).AddHours(-3); (Get-Item -LiteralPath $src).CreationTime = (Get-Date).AddHours(-3)
Copy-Item -LiteralPath $src (Desk 'wd-copy.pdf')
$zone = "$(Get-Content -LiteralPath (Desk 'wd-copy.pdf') -Stream Zone.Identifier -ErrorAction SilentlyContinue)"
$w = Lands 'wd-copy.pdf' $docs; Start-Sleep -Seconds 2
Check 'a copy of a downloaded file carries the mark and goes by its type' ($zone -match 'ZoneId=3' -and (WhereIs 'wd-copy.pdf') -eq $docs) "mark: $zone; is in: $(WhereIs 'wd-copy.pdf')"
$src = "$WdDir\wd-moved.pdf"; Bytes $src; Mark $src
Move-Item -LiteralPath $src (Desk 'wd-moved.pdf')
$w = Lands 'wd-moved.pdf' '下载'
Check 'a downloaded file moved to the desktop is in 下载' ($w -eq '下载') "is in: $w"
Add-Type -AssemblyName System.IO.Compression.FileSystem
New-Item -ItemType Directory -Force "$WdDir\z" | Out-Null; Bytes "$WdDir\z\wd-unpacked.pdf"; (Get-Item "$WdDir\z\wd-unpacked.pdf").LastWriteTime = (Get-Date).AddDays(-2)
[IO.Compression.ZipFile]::CreateFromDirectory("$WdDir\z", "$WdDir\wd.zip"); Mark "$WdDir\wd.zip"
$sh = New-Object -ComObject Shell.Application
$sh.NameSpace($PfDesk).CopyHere($sh.NameSpace("$WdDir\wd.zip").Items().Item(0), 16)
$w = Lands 'wd-unpacked.pdf' $docs 15; Start-Sleep -Seconds 2
$zone = "$(Get-Content -LiteralPath (Desk 'wd-unpacked.pdf') -Stream Zone.Identifier -ErrorAction SilentlyContinue)"
Check 'a file File Explorer unpacks from a downloaded archive goes by its type' ((WhereIs 'wd-unpacked.pdf') -eq $docs) "mark: $zone; is in: $(WhereIs 'wd-unpacked.pdf')"
Bytes (Desk 'wd-intranet.pdf'); Mark (Desk 'wd-intranet.pdf') 1
Bytes (Desk 'wd-trusted.pdf'); Mark (Desk 'wd-trusted.pdf') 2
Start-Sleep -Seconds 3
Check 'files marked as from the local network or a trusted site go by their type' ((WhereIs 'wd-intranet.pdf') -eq $docs -and (WhereIs 'wd-trusted.pdf') -eq $docs) "intranet: $(WhereIs 'wd-intranet.pdf'); trusted: $(WhereIs 'wd-trusted.pdf')"

Case 'the rule applied to what is there, and what is saved'
$plan = Pf rule apply --dry-run
Check 'rule apply --dry-run names the marked file that was there before the rule' ($plan -match 'wd-before.pdf' -and $plan -notmatch 'wd-copy|wd-made|wd-unpacked|wd-hand|wd-chrome') ($plan -replace '\s+', ' ')
Pf rule apply | Out-Null; Start-Sleep -Seconds 1
Check 'applied, it is in 下载' ((WhereIs 'wd-before.pdf') -eq '下载') "is in: $(WhereIs 'wd-before.pdf')"
$cfg = [IO.File]::ReadAllText("$PfApp\config\config.json")
Check 'config.json has the condition in the form that older versions read' (($cfg -replace '\s', '') -match '"cond":"ext","fromWeb":true,"value":\[\]' -and $cfg -notmatch '"fromWeb"\s*,') "$([regex]::Match(($cfg -replace '\s', ''), '.{0,60}fromWeb.{0,40}').Value)"
PfStart
$r = @(Rules)[0]
Check 'after a restart the rule is the same' ($r.name -eq '下载' -and $r.allOf[0].cond -eq 'fromWeb' -and (WhereIs 'wd-chrome.pdf') -eq '下载') "$($r.allOf | ConvertTo-Json -Compress); wd-chrome.pdf is in: $(WhereIs 'wd-chrome.pdf')"
$desc = Pf describe --schema Cond
Check 'describe --schema Cond names it' ($desc -match 'fromWeb') ''
Pf fence create --title 找到的 --rect '700,560,300,200' --smart downloads | Out-Null
$no = Pf fence set 找到的 smartConditions '[{\"cond\":\"fromWeb\",\"value\":null}]'
Check 'a smart fence says that it cannot have the condition' ($no -match 'fromWeb is not a smart fence condition') ($no -replace '\s+', ' ')

Case 'end'
Check 'no error in the log' (@(PfLogErrors).Count -eq 0) "$(@(PfLogErrors) | Select-Object -First 2)"
Log "routes: $(@(Get-Content (PfLogPath) | Select-String 'desktop item routed' | Select-Object -Last 30 | ForEach-Object { $_.Line.Substring(0, 12) + ' ' + ($_.Line -replace '.*reason=', '') }) -join ' || ')"
PfQuit
}

if ($Part -eq 'O') {
Case 'a build without the condition'
PfStart
Pf fence create --title 下载 --rect '40,560,300,200' | Out-Null
Pf rule add --name 下载 --ext zzz --to 下载 --index 0 | Out-Null
PfQuit
$p = "$PfApp\config\config.json"
$j = [IO.File]::ReadAllText($p)
$new = [regex]::Replace($j, '"value":\s*\[\s*"\.zzz"\s*\]', '"fromWeb": true, "value": []')
[IO.File]::WriteAllText($p, $new, (New-Object Text.UTF8Encoding($false)))
PfStart
$r = @(Rules)[0]
Check 'it opens the configuration and shows a rule for no extension' ($new -ne $j -and $r.name -eq '下载' -and $r.allOf[0].cond -eq 'ext' -and @($r.allOf[0].value).Count -eq 0) "$($r.allOf | ConvertTo-Json -Compress)"
Bytes (Desk 'wd-old.pdf'); Mark (Desk 'wd-old.pdf'); Start-Sleep -Seconds 3
Check 'the rule takes no file' ((WhereIs 'wd-old.pdf') -ne '下载' -and (WhereIs 'wd-old.pdf') -ne 'in no fence') "is in: $(WhereIs 'wd-old.pdf')"
PfQuit
}
