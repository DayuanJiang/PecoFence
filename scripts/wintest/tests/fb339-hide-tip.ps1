# The card 「栅栏已隐藏」 (feedback #339): the first time ever that a double-click on the bare
# desktop hides the fences, one card says how they come back; nothing on screen said where
# they went. Chinese interface. Every case starts on fresh PecoFence data (Fresh) and a start
# without a test script, as a user's (cards show only then).
#   A  the first hide by double-click: the card, with the first-start tip's sentence; it is
#      kept as shown; the fences come back by a second double-click and the card leaves
#   B  a second hide, and a hide after the next start: no card
#   C  功能提示 off: no card
#   D  hidden from the command line: no card; the next double-click hide brings it
#   E  「知道了」 closes the card and the fences stay hidden
#   F  a first-start tip is up: the card takes its place, and the tip is back after the fences
#   L  (--var Part=L) the card's title in each of the eleven languages
# A, D, E, F and L fail on a build without the change. Works at 100 % and 150 %.
#   run.sh tests/fb339-hide-tip.ps1                        the checks A to F, about 4 minutes
#   run.sh --var Part=R [--var Look=dark] ...              the picture of the card
trap { PfTrap $_; continue }
if (-not (Get-Variable Part -ErrorAction SilentlyContinue)) { $Part = 'ABCDEF' }
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class UxScr {
  [StructLayout(LayoutKind.Sequential)] public struct PT { public int X, Y; }
  [DllImport("user32.dll")] static extern IntPtr MonitorFromPoint(PT p, uint f);
  [DllImport("shcore.dll")] static extern int GetDpiForMonitor(IntPtr m, int t, out uint x, out uint y);
  // The primary monitor's scale now, as a factor (1.5 at 150 %).
  public static double K() { uint x, y; GetDpiForMonitor(MonitorFromPoint(new PT(), 1), 0, out x, out y); return x / 96.0; }
}
'@
# Under tests/free-placement.sh, --var Scale=150 asks for a session of 2400x1350 at 150 % first
# (UxScaleBack at the end asks for 1600x900 at 100 % again). Every length below is in DIPs times
# the scale the monitor has, so the steps also run as they are on a box that is at 150 %.
if (-not (Get-Variable Scale -ErrorAction SilentlyContinue)) { $Scale = 100 }
if ([int]$Scale -ne 100) {
  Set-Content C:\pf\resize-want.txt "$([int](1600 * [int]$Scale / 100))x$([int](900 * [int]$Scale / 100))@$Scale" -Encoding ASCII
  for ($k = 0; $k -lt 150 -and (Test-Path C:\pf\resize-want.txt); $k++) { Start-Sleep -Seconds 1 }
  Start-Sleep -Seconds 6
}
function UxScaleBack() {
  if ([int]$Scale -eq 100) { return }
  Set-Content C:\pf\resize-want.txt '1600x900' -Encoding ASCII
  for ($k = 0; $k -lt 150 -and (Test-Path C:\pf\resize-want.txt); $k++) { Start-Sleep -Seconds 1 }
}
$K = [UxScr]::K()
function D($v) { return [int][math]::Round($v * $K) }
# The look for pictures: --var Look=dark gives PecoFence's dark theme over Windows' dark wallpaper.
if (-not (Get-Variable Look -ErrorAction SilentlyContinue)) { $Look = '' }
function UxLook() {
  if ($Look -eq 'dark') {
    [G]::SystemParametersInfoW(0x14, 0, 'C:\Windows\Web\Wallpaper\Windows\img19.jpg', 3) | Out-Null
    Start-Sleep -Seconds 2
    Pf settings set theme dark | Out-Null
    Start-Sleep -Seconds 4
  } elseif ($Look -eq 'light') {
    Pf settings set theme light | Out-Null
    Start-Sleep -Seconds 3
  }
}

Add-Type -AssemblyName System.Windows.Forms
$THide = '栅栏已隐藏'
function Cards() { return @([W]::Tops('PecoFence.Notice')) }
function CardTitles() { return ((Cards | ForEach-Object { [L]::Text($_) }) -join ' | ') }
function CardNamed($title) { foreach ($h in Cards) { if ([L]::Text($h) -eq $title) { return $h } }; return [IntPtr]::Zero }
function WaitCard($title, $sec = 6) {
  for ($i = 0; $i -lt $sec * 5; $i++) { $h = CardNamed $title; if ($h -ne [IntPtr]::Zero) { Start-Sleep -Milliseconds 400; return $h }; Start-Sleep -Milliseconds 200 }
  return [IntPtr]::Zero
}
function WaitAnyCard($sec = 5) {
  for ($i = 0; $i -lt $sec * 5; $i++) { if ((Cards).Count -gt 0) { Start-Sleep -Milliseconds 400; return $true }; Start-Sleep -Milliseconds 200 }
  return $false
}
function WaitNoCard($sec = 6) {
  for ($i = 0; $i -lt $sec * 5; $i++) { if ((Cards).Count -eq 0) { return $true }; Start-Sleep -Milliseconds 200 }
  return $false
}
# Starts the build like PfStart, without --test-script: the cards may show.
function PfStartPlain() {
  if (PfAlive) { PfQuit }
  $cur = PfLogPath
  if (Test-Path $cur) {
    New-Item -ItemType Directory -Force "$PfRun\logs" | Out-Null
    $n = @(Get-ChildItem "$PfRun\logs\app-*.log" -ErrorAction SilentlyContinue).Count + 1
    Copy-Item $cur "$PfRun\logs\app-$n.log"
  }
  if (-not (Test-Path "$PfApp\pecofence.exe")) { Copy-Item "$PfBin\*" $PfApp -Force }
  $env:PECOFENCE_INSTANCE = $PfInst
  $env:RUST_LOG = 'pecofence=debug'
  Start-Process "$PfApp\pecofence.exe" -ArgumentList '--portable' -WorkingDirectory $PfApp
  $h = WaitWin 'PecoFence.Control' 20 -Hidden
  Log "started plain $PfInst control=$h"
  Start-Sleep -Seconds 3
}
function Notices() { $j = Get-Content (Join-Path $script:CfgDir 'notices.json') -Raw -ErrorAction SilentlyContinue; if ($j) { return ($j -replace '\s+', ' ') }; return '(none)' }
# Fresh PecoFence data: a first start under a test script (no card shows; the tips and the
# what's-new card count as seen), Chinese, one fence with a file. PecoFence then quits: the next
# PfStartPlain is a user's start on that data.
function Fresh([switch]$TipsOff) {
  if (PfAlive) { PfQuit }
  Remove-Item -Recurse -Force "$PfApp\config" -ErrorAction SilentlyContinue
  PfStart -Lang 'zh-CN'
  $script:CfgDir = Split-Path ((PfJson paths).config)
  if ($TipsOff) { Pf settings set featureTips false | Out-Null }
  ClearFences | Out-Null
  Pf fence create --title '工作' --rect "$(D 300),$(D 150),$(D 360),$(D 220)" | Out-Null
  Start-Sleep -Seconds 1
  Pf item move "$PfDesk\hide-a.txt" "$PfDesk\hide-b.txt" --to '工作' | Out-Null
  UxLook
  Start-Sleep -Seconds 1
  PfQuit
}
# A double-click on the bare desktop, well away from the fence and from the cards' corner.
function DeskDouble() {
  $p = FreeSpot (D 500) (D 620)
  DblClick $p[0] $p[1]; Start-Sleep -Milliseconds 1200
  [G]::MoveTo($p[0] + (D 40), $p[1] + (D 30)); Start-Sleep -Milliseconds 300
}

Case 'setup'
CloseWindows
Set-Culture en-US
DeskFile 'hide-a.txt' | Out-Null
DeskFile 'hide-b.txt' | Out-Null

if ($Part -match 'A') {
  Case 'A the first hide by double-click'
  Fresh
  PfStartPlain
  $before = VisFences
  $any = WaitAnyCard 4
  Check 'A1 a start on that data shows no card' (-not $any -and $before -ge 1) "cards='$(CardTitles)' fence windows=$before"
  DeskDouble
  $c = WaitCard $THide 6
  Check 'A2 the double-click hid the fences and the card came' ($c -ne [IntPtr]::Zero -and (VisFences) -eq 0) "cards='$(CardTitles)' fence windows=$(VisFences)"
  $line = PfWaitLog 'hide tip shown' 3
  Check 'A3 the log says that the card was shown' ([bool]$line) "$line"
  Check 'A4 one card; notices.json keeps it as shown' ((Cards).Count -eq 1 -and (Notices) -match '"hideTipShown": true') "cards=$((Cards).Count) $(Notices)"
  Shot 'a-card-after-the-first-hide'
  DeskDouble
  $gone = WaitNoCard 5
  Check 'A5 a second double-click brings the fences back and the card leaves' ($gone -and (VisFences) -eq $before) "cards='$(CardTitles)' fence windows=$(VisFences)"
}
if ($Part -match 'B') {
  Case 'B once only'
  if (-not (PfAlive)) { Fresh; PfStartPlain; DeskDouble; Start-Sleep -Seconds 2; DeskDouble }
  DeskDouble
  $any = WaitAnyCard 4
  Check 'B1 the second hide: no card' (-not $any -and (VisFences) -eq 0) "cards='$(CardTitles)' fence windows=$(VisFences)"
  DeskDouble
  PfStartPlain
  DeskDouble
  $any = WaitAnyCard 4
  Check 'B2 a hide after the next start: no card' (-not $any -and (VisFences) -eq 0) "cards='$(CardTitles)' fence windows=$(VisFences) $(Notices)"
  DeskDouble
}
if ($Part -match 'C') {
  Case 'C 功能提示 off'
  Fresh -TipsOff
  PfStartPlain
  DeskDouble
  $any = WaitAnyCard 4
  Check 'C1 with 功能提示 off the hide shows no card' (-not $any -and (VisFences) -eq 0) "cards='$(CardTitles)' fence windows=$(VisFences) $(Notices)"
  DeskDouble
}
if ($Part -match 'D') {
  Case 'D hidden from the command line'
  Fresh
  PfStartPlain
  Pf fence hide-all | Out-Null; Start-Sleep -Milliseconds 1200
  $any = WaitAnyCard 4
  Check 'D1 hidden from the command line: no card' (-not $any -and (VisFences) -eq 0) "cards='$(CardTitles)' fence windows=$(VisFences)"
  Pf fence show-all | Out-Null; Start-Sleep -Milliseconds 1200
  DeskDouble
  $c = WaitCard $THide 6
  Check 'D2 the next hide by double-click brings the card' ($c -ne [IntPtr]::Zero -and (VisFences) -eq 0) "cards='$(CardTitles)' fence windows=$(VisFences)"
  Pf fence show-all | Out-Null
  $gone = WaitNoCard 5
  Check 'D3 the fences shown again from the command line: the card leaves' ($gone -and (VisFences) -ge 1) "cards='$(CardTitles)' fence windows=$(VisFences)"
}
if ($Part -match 'E') {
  Case 'E the button'
  Fresh
  PfStartPlain
  DeskDouble
  $c = WaitCard $THide 6
  if ($c -ne [IntPtr]::Zero) { $r = Rect $c; [G]::Click($r.R - (D 60), $r.B - (D 32)); Start-Sleep -Milliseconds 900 }
  $gone = WaitNoCard 4
  Check 'E1 「知道了」 closes the card and the fences stay hidden' ($c -ne [IntPtr]::Zero -and $gone -and (VisFences) -eq 0) "cards='$(CardTitles)' fence windows=$(VisFences)"
  DeskDouble
  Check 'E2 a double-click then shows the fences' ((VisFences) -ge 1) "fence windows=$(VisFences)"
}
if ($Part -match 'F') {
  Case 'F over a first-start tip'
  if (PfAlive) { PfQuit }
  Remove-Item -Recurse -Force "$PfApp\config" -ErrorAction SilentlyContinue
  PfStartPlain
  $tip = WaitAnyCard 8
  $tipTitle = CardTitles
  DeskDouble
  # A first start takes Windows' display language: English on the boxes.
  $c = WaitCard 'Fences are hidden' 6
  $now = CardTitles
  Check 'F1 the card takes the place of the first-start tip' ($tip -and $c -ne [IntPtr]::Zero -and (Cards).Count -eq 1) "before: '$tipTitle'; after the hide: '$now'"
  $text = if ($c -ne [IntPtr]::Zero) { (OcrWindow $c 'card') -replace '\s+', ' ' } else { '' }
  Check 'F1 the card says how the fences come back' ($text -match 'Double-click again to show them') "card text: $text"
  DeskDouble
  Start-Sleep -Seconds 2
  Check 'F2 the tip is back once the fences show again' ((Cards).Count -eq 1 -and (CardTitles) -eq $tipTitle) "cards now: '$(CardTitles)'"
}
if ($Part -match 'L') {
  Case 'L the title in each language'
  $want = @{ 'zh-CN' = '栅栏已隐藏'; 'en' = 'Fences are hidden'; 'ja' = 'フェンスを非表示にしました'; 'zh-TW' = '圍欄已隱藏'; 'ko' = '펜스를 숨겼습니다'; 'de' = 'Bereiche ausgeblendet'; 'fr' = 'Groupes masqués'; 'es' = 'Grupos ocultos'; 'pt-BR' = 'Grupos ocultos'; 'ru' = 'Области скрыты'; 'it' = 'Riquadri nascosti'; 'tr' = 'Kutular gizlendi'; 'pl' = 'Panele są ukryte' }
  Fresh
  foreach ($lang in $want.Keys) {
    PfStartPlain
    Pf settings set language $lang | Out-Null; Start-Sleep -Milliseconds 800
    DeskDouble
    $any = WaitAnyCard 6
    $title = CardTitles
    Check "L $lang" ($any -and $title -eq $want[$lang]) "card: '$title', wanted '$($want[$lang])'"
    Crop "l-$lang" ([Windows.Forms.Screen]::PrimaryScreen.Bounds.Width - (D 600)) ([Windows.Forms.Screen]::PrimaryScreen.Bounds.Height - (D 340)) (D 600) (D 340) | Out-Null
    DeskDouble
    PfQuit
    # The card counts as never shown for the next language.
    $f = Join-Path $script:CfgDir 'notices.json'; $j = Get-Content $f -Raw | ConvertFrom-Json; $j.hideTipShown = $false
    [IO.File]::WriteAllText($f, ($j | ConvertTo-Json), (New-Object Text.UTF8Encoding($false)))
  }
}
if ($Part -match 'R') {
  Case 'the picture'
  $AnimWas = [Anim]::Get(); [Anim]::Set($true)
  Fresh
  PfStartPlain
  Start-Sleep -Seconds 2
  Shot 'r-before-the-double-click'
  DeskDouble
  $c = WaitCard $THide 6
  Start-Sleep -Milliseconds 800
  Shot 'r-after-the-double-click'
  $b = [Windows.Forms.Screen]::PrimaryScreen.Bounds
  Crop 'r-corner' ($b.Width - (D 520)) ($b.Height - (D 300)) (D 520) (D 300) | Out-Null
  if ($c -ne [IntPtr]::Zero) { $r = Rect $c; Log "MEASURE card rect $($r.L),$($r.T),$($r.R),$($r.B)" }
  Check 'pictures taken' $true "cards='$(CardTitles)' fence windows=$(VisFences)"
  DeskDouble
  [Anim]::Set($AnimWas)
}
PfQuit
UxScaleBack
