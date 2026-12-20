# Facts of the PC that open reports turned on and the log did not hold, so that the reporter had to be asked:
#   1 where Windows sends the wheel (feedback #347: a fence scrolled only after a click): a line at the start
#     and in the 反馈 form's system block, for both of Windows' settings
#   2 the Desktop folder's integrity label (feedback #363, GitHub #282: Windows' box about internet security
#     settings at every open): a line at the start, and in the system block when it is low
#   3 a fully transparent fence under the pointer (feedback #327): the count in the system block, one line a run
#   4 a delete's outcome with the place of the files (feedback #345)
#   5 自动隐藏滚动条 (feedback #286: the report did not say whether the switch was on): in the start line of the
#     settings and in the system block's theme line, off as installed and on
# The steps change Windows' wheel setting and the Desktop folder's label and put both back.
trap { PfTrap $_; continue }
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class Wr {
  [DllImport("user32.dll", SetLastError=true)] static extern bool SystemParametersInfoW(uint action, uint param, ref uint value, uint flags);
  [DllImport("user32.dll", SetLastError=true)] static extern bool SystemParametersInfoW(uint action, uint param, IntPtr value, uint flags);
  public static uint Get() { uint v = 99; SystemParametersInfoW(0x201C, 0, ref v, 0); return v; }
  public static bool Set(uint v) { return SystemParametersInfoW(0x201D, 0, (IntPtr)v, 0); }
}
'@
function Lines() { return @(Get-Content (PfLogPath) -Encoding UTF8) }
# The last line of the program that matches (the test script's own "feedback-info" line holds the whole log).
function Line($re) { return "$(@(Lines | Where-Object { $_ -match $re -and $_ -notmatch 'feedback-info \{' }) | Select-Object -Last 1)" -replace '^\S+\s+\S+\s+\S+\s+', '' }
function WaitLine($re, $sec = 15) { for ($i = 0; $i -lt $sec * 5; $i++) { if (Line $re) { return $true }; Start-Sleep -Milliseconds 200 }; return $false }
$routing = [Wr]::Get()
$label0 = "$(& icacls.exe $PfDesk 2>&1 | Out-String)"

Case '1 the wheel, sent to the window with the keyboard'
CloseWindows
Set-Content -LiteralPath (Join-Path $PfDesk 'pc-fact.txt') -Value 'x'
$set = [Wr]::Set(0)
PfStart @('sleep 6000', 'feedback-info', 'sleep 3600000')
$fi = FeedbackInfo 30
Check 'the start line says that the wheel goes to the window with the keyboard' ($set -and (Line 'Windows sends the wheel to') -match 'what="?the window with the keyboard"? *$') (Line 'Windows sends the wheel to')
Check 'and so does the 反馈 form''s system block' ("$($fi.system.windows)" -match '^build \d+, wheel to the window with the keyboard$') "$($fi.system.windows)"
Check 'the Desktop folder has no low label: the start line says none or medium, the block is silent' ((WaitLine 'desktop folder: its integrity label') -and (Line 'desktop folder: its integrity label') -match 'what="?(none|medium)"? place="?fixed\+system' -and "$($fi.system.windows)" -notmatch 'integrity label') "$(Line 'desktop folder: its integrity label') | $($fi.system.windows)"
PfQuit
[Wr]::Set($routing) | Out-Null

Case '2 the wheel as Windows sends it by default, the Desktop folder labelled low'
& icacls.exe $PfDesk /setintegritylevel '(OI)(CI)L' | Out-Null
PfStart @('sleep 6000', 'feedback-info', 'sleep 3600000')
$fi = FeedbackInfo 30
Check 'the wheel goes to the window under the pointer, in the line and in the block' ($routing -eq 2 -and (Line 'Windows sends the wheel to') -match 'what="?the window under the pointer"? *$' -and "$($fi.system.windows)" -match ', wheel to the window under the pointer') "routing $routing; $(Line 'Windows sends the wheel to') | $($fi.system.windows)"
Check 'the Desktop folder''s label is low in the start line and in the block' ((WaitLine 'desktop folder: its integrity label') -and (Line 'desktop folder: its integrity label') -match 'what="?low"?' -and "$($fi.system.windows)" -match ", Desktop folder's integrity label low$") "$(Line 'desktop folder: its integrity label') | $($fi.system.windows)"
& icacls.exe $PfDesk /setintegritylevel '(OI)(CI)M' | Out-Null

Case '3 a fully transparent fence under the pointer'
ClearFences | Out-Null
Pf fence create --title Clear --rect '500,250,420,300' | Out-Null
Pf item move (Join-Path $PfDesk 'pc-fact.txt') --to Clear | Out-Null
Pf fence set Clear opacity transparent | Out-Null
# A new run: its 反馈 form counts the fully transparent fences, and the line below is said once a run.
PfQuit
PfStart @('sleep 5000', 'feedback-info', 'sleep 3600000')
$fi = FeedbackInfo 30
Check 'the system block counts the fully transparent fences and those that keep clear under the pointer' ("$($fi.system.workspace)" -match ', 1 fully transparent \(0 keep clear under the pointer\)$') "$($fi.system.workspace)"
ParkMouse; Start-Sleep -Seconds 2
$n = @(Lines | Where-Object { $_ -match 'a fully transparent fence has the pointer over it' -and $_ -notmatch 'feedback-info \{' }).Count
$p = ItemAt 'Clear' 'pc-fact'
[G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 800; ParkMouse; Start-Sleep -Milliseconds 600; [G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 800
$said = @(Lines | Where-Object { $_ -match 'a fully transparent fence has the pointer over it' -and $_ -notmatch 'feedback-info \{' })
Check 'one line in this run, however often the pointer comes: the plate shows, the fence does not keep clear' ($said.Count -eq 1 -and $said[0] -match 'plate_shows=true keeps_clear=false peeking=false floating=false') "lines before $n, now $($said.Count): $($said[0] -replace '^\S+\s+\S+\s+\S+\s+', '')"

Case '5 自动隐藏滚动条 in the start line and in the system block'
Check 'off as installed: the start line and the block say so' ((Line 'settings at start') -match ' hide_scrollbar=false ' -and "$($fi.system.theme)" -match ', hideScrollbar off, ') "start line: $((Line 'settings at start') -replace '^.*(autostart=\S+ hide_scrollbar=\S+).*$', '$1'); block: $($fi.system.theme)"
Pf settings set rollUp.hideInactiveScrollbar true | Out-Null
PfQuit
PfStart @('sleep 5000', 'feedback-info', 'sleep 3600000')
$fi = FeedbackInfo 30
Check 'switched on: the next start''s line and the block say so' ((Line 'settings at start') -match ' hide_scrollbar=true ' -and "$($fi.system.theme)" -match ', hideScrollbar on, ') "start line: $((Line 'settings at start') -replace '^.*(autostart=\S+ hide_scrollbar=\S+).*$', '$1'); block: $($fi.system.theme)"

Case '4 a delete''s outcome names the place'
$p = ItemAt 'Clear' 'pc-fact'
[G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 500
[G]::Press(0x2E)
$done = WaitLine 'shell delete finished' 20
Check 'the file went to the Recycle Bin and the line has gone, the count and the place' ($done -and (Line 'shell delete finished') -match 'count=1 gone=true permanent=false recycled=(true|false) place="?fixed\+system"? ms=' -and -not (Test-Path -LiteralPath (Join-Path $PfDesk 'pc-fact.txt'))) (Line 'shell delete finished')
PfQuit
Remove-Item -LiteralPath (Join-Path $PfDesk 'pc-fact.txt') -Force -ErrorAction SilentlyContinue
$label1 = "$(& icacls.exe $PfDesk 2>&1 | Out-String)"
Check 'the wheel setting is as it was, and the Desktop folder is not labelled low' ([Wr]::Get() -eq $routing -and $label1 -notmatch 'Low Mandatory Level') "routing $([Wr]::Get()) (was $routing); label before: $(($label0 -split "`n" | Where-Object { $_ -match 'Mandatory' }) -join ' '); now: $(($label1 -split "`n" | Where-Object { $_ -match 'Mandatory' }) -join ' ')"
