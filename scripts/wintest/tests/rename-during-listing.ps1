# A listing of the desktop folders that was read before PecoFence renamed a file and is taken up
# after it (found on a Windows 10 guest, once in three runs of new-rename: the list of a batch of
# changes is read on a thread of its own since this round, and the rename by the name box came
# between its read and its use). The old listing still had the file under its old name: the
# renamed icon left its fence, the old name came into 「桌面」 as a new file, and 0.4 s later the
# next batch put the icon back, no longer selected. Now a listing older than a rename of
# PecoFence's own is thrown away and the folders are listed again.
# The same for a file that is cut and pasted into a fence before PecoFence has heard of it (the
# paste reads the desktop itself): the old listing did not have the file yet, so it left the
# fence again and came back into 「桌面」 as a new file.
# A debug build holds the listing back between its read and its use
# (PECOFENCE_TEST_HELD_DESKTOP_LIST_MS): a file written to the desktop starts the listing; the
# name box renames an icon of a fence while it is held (part R), a new desktop file is pasted
# into a fence while it is held (part P).
#   run.sh --bin target/wintest-bin-debug [--var Part=RP] tests/rename-during-listing.ps1
trap { PfTrap $_; continue }
if (-not $Part) { $Part = 'RP' }
# The first line after line $from of the log that matches, within $sec seconds.
function WaitNew([int]$from, $regex, $sec = 5) {
  for ($i = 0; $i -lt $sec * 5; $i++) { $m = @(LogFrom $from | Where-Object { $_ -match $regex }) | Select-Object -First 1; if ($m) { return $m }; Start-Sleep -Milliseconds 200 }
  return $null
}
function LogLen() { return @(Get-Content (PfLogPath) -Encoding UTF8 -ErrorAction SilentlyContinue).Count }
function LogFrom([int]$n) { return @(Get-Content (PfLogPath) -Encoding UTF8 -ErrorAction SilentlyContinue | Select-Object -Skip $n) }
function Copied() { return ((@([Windows.Forms.Clipboard]::GetFileDropList()) | ForEach-Object { [IO.Path]::GetFileName($_) } | Sort-Object) -join ',') }
Add-Type -AssemblyName System.Windows.Forms

Case 'setup: a fence with one icon, the listing held 2 s'
Get-ChildItem -LiteralPath $PfDesk -Filter 'rdl *' -ErrorAction SilentlyContinue | Remove-Item -Force -ErrorAction SilentlyContinue
$env:PECOFENCE_TEST_HELD_DESKTOP_LIST_MS = '2000'
PfStart
Remove-Item Env:\PECOFENCE_TEST_HELD_DESKTOP_LIST_MS
Start-Sleep -Seconds 3
[void](ClearFences)
Pf fence create --title Alpha --rect '300,120,340,240' | Out-Null
Set-Content -LiteralPath (Join-Path $PfDesk 'rdl one.txt') 'x'
[void](WaitItemFence 'rdl one.txt' (FenceGet (@(PfJson fence list) | Where-Object { $_.kind -eq 'inbox' })[0].id).title 12)
Pf item move (Join-Path $PfDesk 'rdl one.txt') --to Alpha | Out-Null
Start-Sleep -Seconds 4
Check 'setup: the icon is in the fence' ((ItemFence 'rdl one.txt') -eq 'Alpha') "in '$(ItemFence 'rdl one.txt')'"

if ($Part -match 'R') {
Case 'R a rename by the name box while a listing of the desktop is held'
$p = ItemPt Alpha 'rdl one'
if (-not $p) { $p = ItemPt Alpha 'rdl one.txt' }
[G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 500
[G]::Press(0x71)
$box = WaitWin 'PecoFence.Rename' 4
$from = LogLen
# Another file comes to the desktop: its batch has the folders listed, and the listing is held.
Set-Content -LiteralPath (Join-Path $PfDesk 'rdl other.dat') 'x'
$began = WaitNew $from 'desktop change batch: the desktop folders are listed off the UI thread first'
Start-Sleep -Milliseconds 500
[G]::Type('rdl renamed'); Start-Sleep -Milliseconds 200; [G]::Press(0x0D)
$renamed = WaitNew $from 'item renamed .*rdl renamed'
# Where the icon is in the second after the listing came back, and at the end.
$seen = @()
foreach ($i in 1..16) { Start-Sleep -Milliseconds 250; $seen += "$(ItemFence 'rdl renamed.txt')|$(ItemFence 'rdl one.txt')" }
$log = LogFrom $from
$listed = @($log | Where-Object { $_ -match 'desktop folders listed off the UI thread for a batch of changes' })
$new = @($log | Where-Object { $_ -match 'desktop item routed reason="new item"' })
$places = @($seen | Select-Object -Unique) -join ' ; '
[Windows.Forms.Clipboard]::Clear(); Start-Sleep -Milliseconds 150
Chord 0x11 0x43; Start-Sleep -Milliseconds 600
$got = Copied
[Windows.Forms.Clipboard]::Clear()
Shot 'rdl-after'
Log "RDL name box $($box -ne [IntPtr]::Zero); the listing began before the rename: $([bool]$began); renamed: $([bool]$renamed); listings back: $($listed.Count) ($(($listed | ForEach-Object { if ($_ -match ' old=(\w+)') { $Matches[1] } }) -join ', ') old); files taken for new: $($new.Count); the renamed icon | the old name, every 250 ms: $places; Ctrl+C copied '$got'"
Check 'setup: the listing was read before the rename and came back after it' ($box -ne [IntPtr]::Zero -and $began -and $renamed -and $listed.Count -ge 1) "name box $($box -ne [IntPtr]::Zero); began $([bool]$began); renamed $([bool]$renamed); listings back $($listed.Count)"
Check 'the renamed icon stays in its fence all along, and the old name is never an icon again' (@($seen | Where-Object { $_ -ne 'Alpha|' }).Count -eq 0) "the renamed icon | the old name, every 250 ms: $places"
Check 'one file was taken for a new one: the file that came to the desktop' ($new.Count -eq 1) "lines 'desktop item routed reason=new item': $($new.Count)"
Check 'the renamed icon is still the selected one: Ctrl+C copies it' ($got -eq 'rdl renamed.txt') "copied '$got'; in front: $(Fg)"
Start-Sleep -Seconds 5
}

if ($Part -match 'P') {
Case 'P a new desktop file cut and pasted into the fence while a listing of the desktop is held'
$from = LogLen
Set-Content -LiteralPath (Join-Path $PfDesk 'rdl early.dat') 'x'
$began = WaitNew $from 'desktop change batch: the desktop folders are listed off the UI thread first'
Start-Sleep -Milliseconds 300
# This file is not in the listing that is held, and PecoFence has not heard of it.
$x = Join-Path $PfDesk 'rdl pasted.dat'
Set-Content -LiteralPath $x 'x'
$data = New-Object Windows.Forms.DataObject
$list = New-Object Collections.Specialized.StringCollection; [void]$list.Add($x)
$data.SetFileDropList($list)
$data.SetData('Preferred DropEffect', (New-Object IO.MemoryStream (, [byte[]](2, 0, 0, 0))))
[Windows.Forms.Clipboard]::SetDataObject($data, $true)
$r = (FenceGet Alpha).windowRect
[G]::Click($r.x + 150, $r.y + $r.h - 40); Start-Sleep -Milliseconds 300
Chord 0x11 0x56
$seen = @()
foreach ($i in 1..24) { Start-Sleep -Milliseconds 250; $seen += "$(ItemFence 'rdl pasted.dat')" }
[Windows.Forms.Clipboard]::Clear()
$log = LogFrom $from
$listed = @($log | Where-Object { $_ -match 'desktop folders listed off the UI thread for a batch of changes' })
$first = [array]::IndexOf($seen, 'Alpha')
$after = if ($first -ge 0) { @($seen[$first..($seen.Count - 1)] | Select-Object -Unique) -join ' ; ' } else { 'never in the fence' }
Shot 'rdl-pasted'
Log "RDL P the listing began before the file: $([bool]$began); listings back: $($listed.Count) ($(($listed | ForEach-Object { if ($_ -match ' old=(\w+)') { $Matches[1] } }) -join ', ') old); the pasted file's fence every 250 ms: $((@($seen | Select-Object -Unique) | ForEach-Object { if ($_) { $_ } else { 'none' } }) -join ' ; ')"
Check 'P setup: a listing was held while the file was pasted' ($began -and $listed.Count -ge 1) "began $([bool]$began); listings back $($listed.Count)"
Check 'P: once in the fence, the pasted file stays in it' ($first -ge 0 -and $after -eq 'Alpha') "from its first time in the fence on: $after"
}

Case 'cleanup'
if (PfAlive) { PfQuit }
Get-ChildItem -LiteralPath $PfDesk -Filter 'rdl *' -ErrorAction SilentlyContinue | Remove-Item -Force -ErrorAction SilentlyContinue
