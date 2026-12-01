# Feedback #253: "有些客户端快捷方式无法添加到栅栏中". A Store app dragged out of the Start menu's
# 全部 list onto a fence came to the fence the rules pick for a new file (程序), not to the fence it
# was dropped on: Windows writes its shortcut a moment after the drop and under another name than
# the drag described ("Feedback Hub", written as "Feedback Hub.lnk"), so nothing claimed it.
# The steps drag a classic program and a Store app from the Start menu onto a fence of their own,
# with the first-run fences and rules in place (程序 sends new programs to Programs).
# 100 % scale, English Windows (the Start menu's labels are read from the screen).
#   --var Rec=before / after records the Store app's drag for the before / after animation.
if (-not (Get-Variable Rec -ErrorAction SilentlyContinue)) { $Rec = '' }
if ($Rec) { . C:\pf\kit\rec.ps1 }

# Opens the Start menu's list of all apps and drags the app named $label from it to a point.
function DragFromAllApps($label, $x, $y) {
  [G]::Press(0x5B); Start-Sleep -Seconds 2
  $pin = OcrFind '^Pinned$' 480 190 320 80
  if (-not $pin) { Log 'Start menu: no "Pinned" heading'; [G]::Press(0x1B); return $false }
  # The 「All」 button stands at the right end of the heading's row.
  [G]::Click(($pin[0] + 465), $pin[1]); Start-Sleep -Seconds 2
  $q = OcrFind "^$label$" 560 250 400 520
  if (-not $q) { Log "Start menu: no $label in the list"; [G]::Press(0x1B); Start-Sleep -Milliseconds 300; [G]::Press(0x1B); return $false }
  DragTo ($q[0] - 60) $q[1] $x $y 30
  Start-Sleep -Seconds 4
  return $true
}
function FenceOf($file) { return "$(ItemFence $file)" }

Case 'setup'
PfStart
Start-Sleep -Seconds 2
Pf fence create --title 'Work' --rect '1140,120,200,300' | Out-Null
Start-Sleep -Seconds 1
$wr = (FenceGet 'Work').windowRect
$tx = [int]($wr.x + $wr.w / 2); $ty = [int]($wr.y + $wr.h - 60)
$rule = @(Rules | Where-Object { $_.enabled }) | Select-Object -First 1
Check 'the first-run rules are there and the fence Work is made' ($rule -and $wr.w -gt 0) "rules=$(@(Rules).Count) work=$($wr.x),$($wr.y),$($wr.w),$($wr.h)"

Case 'A a classic program from the Start menu onto the fence'
$okA = DragFromAllApps 'Calculator' $tx $ty
Check 'A the shortcut is in the fence it was dropped on' ($okA -and (FenceOf 'Calculator.lnk') -eq 'Work') "dragged $okA; Calculator.lnk is in '$(FenceOf 'Calculator.lnk')'"

Case 'B a Store app from the Start menu onto the fence'
if ($Rec) { RecStart "fb253-$Rec" -X 440 -Y 0 -W 1160 -H 860 -Fps 12; Start-Sleep -Milliseconds 400; RecMark 'Drag the Store app out of the Start menu onto the fence' }
$okB = DragFromAllApps 'Feedback Hub' $tx $ty
if ($Rec) { RecMark 'Let go'; Start-Sleep -Seconds 3; RecStop }
Check 'B the shortcut is in the fence it was dropped on' ($okB -and (FenceOf 'Feedback Hub.lnk') -eq 'Work') "dragged $okB; Feedback Hub.lnk is in '$(FenceOf 'Feedback Hub.lnk')'"
$line = @(Get-Content (PfLogPath) -Encoding UTF8 | Where-Object { $_ -match 'shell drop finished' }) | Select-Object -Last 1
Check 'B the log says that nothing was written yet and that the next shortcuts are claimed' ($line -match 'written=0' -and $line -match 'claims=true') "line=$line"

Case 'C the classic program a second time'
$okC = DragFromAllApps 'Calculator' $tx $ty
Check 'C the second shortcut is in the fence too' ($okC -and (FenceOf 'Calculator (2).lnk') -eq 'Work') "dragged $okC; Calculator (2).lnk is in '$(FenceOf 'Calculator (2).lnk')'"

Case 'cleanup'
[G]::Press(0x1B)
PfQuit
foreach ($n in 'Calculator.lnk', 'Calculator (2).lnk', 'Feedback Hub.lnk') { Remove-Item -LiteralPath (Join-Path $PfDesk $n) -Force -ErrorAction SilentlyContinue }
Check 'the shortcuts made are gone from the desktop' (-not (Test-Path -LiteralPath (Join-Path $PfDesk 'Feedback Hub.lnk'))) ''
