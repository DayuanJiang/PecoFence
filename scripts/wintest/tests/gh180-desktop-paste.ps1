# GitHub #180 (comment of 2026-11-22: "using Ctrl+V on the desktop fails to paste files"): a copied
# file pasted with Ctrl+V arrives on the desktop and shows, by every way the keyboard gets there:
#   desk   after a click on an empty spot of the desktop
#   fence  after a click on an empty part of a fence
#   inbox  after a click on an icon of the desktop fence
#   wind   after Win+D with a window open
# each with Windows' own desktop icons hidden and shown, and with the desktop fence arranged like
# the desktop and as a plain fence (15 cases, a fresh file each), then a file copied in a fence
# and pasted on the desktop (its copy beside it), and a cut file. At the end a quick Ctrl+V on
# a fence right after a click on the desktop, five times: the desktop's Ctrl+V is still
# registered then (PecoFence's own windows bring no foreground event), PecoFence hands the key
# on to the fence, and the Ctrl is up again before it does (found on a box just started, where
# the hand-over took 78 ms: a V alone went on and nothing was pasted).
trap { PfTrap $_; continue }
. C:\pf\kit\deskicons.ps1
$GpSrc = "$PfRun\gp-src"
function GpClean() { Get-ChildItem -LiteralPath $PfDesk -Filter 'gp *' -ErrorAction SilentlyContinue | Remove-Item -Force -ErrorAction SilentlyContinue }
# A file of another folder on the clipboard, as File Explorer's Ctrl+C puts it there (a copy).
function GpCopy($leaf) {
  $p = Join-Path $GpSrc $leaf
  Set-Content -LiteralPath $p -Value "paste $leaf" -Encoding ASCII
  $c = New-Object Collections.Specialized.StringCollection; $c.Add($p) | Out-Null
  [Windows.Forms.Clipboard]::SetFileDropList($c)
  Start-Sleep -Milliseconds 300
}
function GpWait($leaf, $sec = 6) {
  for ($i = 0; $i -lt $sec * 4; $i++) { if (Test-Path -LiteralPath (Join-Path $PfDesk $leaf)) { return $true }; Start-Sleep -Milliseconds 250 }
  return $false
}
# Is the file one of Windows' own desktop icons?
function GpWinIcon($leaf) {
  $stem = [IO.Path]::GetFileNameWithoutExtension($leaf)
  foreach ($l in [DeskIcons]::List()) { $n = ($l -split '\|')[0].Trim(); if ($n -eq $leaf -or $n -eq $stem) { return $true } }
  return $false
}
function GpEnter($how) {
  switch ($how) {
    'desk' { $p = DeskClick 900 700; Log "desk: clicked $($p -join ','), foreground $(Fg)" }
    'fence' { $w = (FenceGet 'Bravo').windowRect; [G]::Click($w.x + $w.w - 30, $w.y + $w.h - 24); Start-Sleep -Milliseconds 500 }
    'inbox' {
      $it = @(PfJson item list --fence $script:Inbox) | Where-Object { $_ -and $_.fileName -eq 'gp 桌面上.txt' } | Select-Object -First 1
      $p = ItemPt $script:Inbox $it.name
      [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 500
    }
    'wind' {
      Start-Process notepad.exe; Start-Sleep -Seconds 2
      Chord 0x5B 0x44; Start-Sleep -Milliseconds 1500
      Log "wind: after Win+D, foreground $(Fg)"
    }
  }
}

Case 'setup'
CloseWindows
GpClean
Remove-Item -Recurse -Force $GpSrc -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $GpSrc | Out-Null
DeskFile 'gp 桌面上.txt' | Out-Null
DeskFile 'gp 栏里.txt' | Out-Null
PfStart -Lang 'zh-CN'
Start-Sleep -Seconds 3
ClearFences | Out-Null
$script:Inbox = (@(PfJson fence list) | Where-Object { $_ -and $_.kind -eq 'inbox' } | Select-Object -First 1).title
$r = FreeRect 300 260 1200 80
Pf fence create --title Bravo --rect "$($r[0]),$($r[1]),300,260" | Out-Null
Pf item move "$PfDesk\gp 栏里.txt" --to Bravo | Out-Null
Start-Sleep -Seconds 2
$f = FenceGet $Inbox
Check 'a fresh start: Windows icons hidden, the desktop fence arranged like the desktop' ($f.desktopLayout -and -not [W]::IconsVisible()) "desktopLayout=$($f.desktopLayout) Windows icons shown=$([W]::IconsVisible()); '$(ItemFence 'gp 桌面上.txt')' holds the desktop file, '$(ItemFence 'gp 栏里.txt')' the fence file"

$n = 0
foreach ($layout in $true, $false) {
  foreach ($hidden in $true, $false) {
    Pf fence set inbox desktopLayout "$layout".ToLower() | Out-Null
    Pf settings set hideRealIcons "$hidden".ToLower() | Out-Null
    Start-Sleep -Seconds 3
    $iconsShown = [W]::IconsVisible()
    $what = "$(if ($hidden) { 'Windows icons hidden' } else { 'Windows icons shown' }), the desktop fence $(if ($layout) { 'arranged like the desktop' } else { 'a plain fence' })"
    Case "Ctrl+V: $what"
    Log "state: hideRealIcons=$hidden desktopLayout=$layout; Windows icons shown=$iconsShown"
    Check "$what is what the desktop shows" ($iconsShown -eq (-not $hidden)) "Windows icons shown=$iconsShown"
    foreach ($how in 'desk', 'fence', 'inbox', 'wind') {
      # With Windows' icons shown, the desktop fence arranged like the desktop is not on screen.
      if ($how -eq 'inbox' -and -not $hidden -and $layout) { continue }
      $n++
      $leaf = 'gp {0:d2} {1}.txt' -f $n, $how
      GpCopy $leaf
      GpEnter $how
      $front = Fg
      Chord 0x11 0x56
      $there = GpWait $leaf
      Start-Sleep -Milliseconds 1200
      $in = ItemFence $leaf
      $win = if ($iconsShown) { GpWinIcon $leaf } else { $false }
      $want = if ($how -eq 'fence') { 'Bravo' } elseif ($hidden) { $Inbox } else { '' }
      $shows = if ($want) { $in -eq $want } else { $win -or [bool]$in }
      if (-not $there -or -not $shows) { Shot "paste-$n-$how" }
      Check "$how, $($what): the file is on the desktop" $there "foreground at the key: $front; log: $((@(PfLogAll | Where-Object { $_ -match 'Ctrl\+V|paste' } | Select-Object -Last 2) | ForEach-Object { $_ -replace '^\S+\s+\S+\s+', '' }) -join ' || ')"
      Check "$how, $($what): it shows $(if ($want) { "in '$want'" } else { 'as a Windows icon or in a fence' })" $shows "in fence '$in', Windows icon=$win"
      if ($how -eq 'wind') { Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process -Force; Start-Sleep -Milliseconds 500 }
      Remove-Item -LiteralPath (Join-Path $PfDesk $leaf) -Force -ErrorAction SilentlyContinue
      Start-Sleep -Milliseconds 700
    }
  }
}
Pf fence set inbox desktopLayout true | Out-Null
Pf settings set hideRealIcons true | Out-Null
Start-Sleep -Seconds 3

Case 'a file copied in a fence, Ctrl+V after a click on the desktop'
$before = @(Get-ChildItem -LiteralPath $PfDesk | ForEach-Object { $_.Name })
$p = CellPt 'Bravo' 0
[G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 500
Chord 0x11 0x43; Start-Sleep -Milliseconds 800
$clip = (@(ClipFiles) | ForEach-Object { Split-Path $_ -Leaf }) -join ' | '
DeskClick 900 700 | Out-Null
Chord 0x11 0x56
$copy = $null
for ($i = 0; $i -lt 24 -and -not $copy; $i++) { Start-Sleep -Milliseconds 250; $copy = @(Get-ChildItem -LiteralPath $PfDesk | Where-Object { $_.Name -like 'gp 栏里*' -and $before -notcontains $_.Name } | ForEach-Object { $_.Name }) | Select-Object -First 1 }
Start-Sleep -Milliseconds 1200
Check 'the copy is on the desktop' ([bool]$copy) "clipboard '$clip'; new on the desktop: '$copy'"
Check 'the copy is in the desktop fence' ($copy -and (ItemFence $copy) -eq $Inbox) "in '$(if ($copy) { ItemFence $copy })'"
if ($copy) { Remove-Item -LiteralPath (Join-Path $PfDesk $copy) -Force -ErrorAction SilentlyContinue }

Case 'a file cut in a fence, Ctrl+V after a click on the desktop'
$p = CellPt 'Bravo' 0
[G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 500
Chord 0x11 0x58; Start-Sleep -Milliseconds 800
DeskClick 900 700 | Out-Null
Chord 0x11 0x56
Start-Sleep -Seconds 2
Check 'the cut file moved to the desktop fence' ((WaitItemFence 'gp 栏里.txt' $Inbox 6) -eq $Inbox) "in '$(ItemFence 'gp 栏里.txt')'; file there=$(Test-Path -LiteralPath (Join-Path $PfDesk 'gp 栏里.txt'))"

Case 'a quick Ctrl+V on a fence after a click on the desktop'
$quick = 0
foreach ($i in 1..5) {
  $leaf = "gp quick $i.txt"
  GpCopy $leaf
  DeskClick 900 700 | Out-Null
  GpEnter 'fence'
  # Ctrl is let go right after the V, as a quick hand does: no pause between the keys.
  [G]::KeyDown(0x11); [G]::Press(0x56); [G]::KeyUp(0x11)
  if ((GpWait $leaf 4) -and (WaitItemFence $leaf 'Bravo' 4) -eq 'Bravo') { $quick++ } else { Shot "quick-$i" }
  Start-Sleep -Milliseconds 600
  Remove-Item -LiteralPath (Join-Path $PfDesk $leaf) -Force -ErrorAction SilentlyContinue
  Start-Sleep -Milliseconds 600
}
$handed = @(PfLogAll | Where-Object { $_ -match 'Ctrl\+V passed on to the window in front' } | Select-Object -Last 5 | ForEach-Object { if ($_ -match 'ctrl_held=(\w+)') { $Matches[1] } else { 'not said' } })
Check 'five quick Ctrl+V on a fence each pasted the file into it' ($quick -eq 5) "pasted $quick of 5; Ctrl still held at the hand-over: $($handed -join ', ')"

Case 'cleanup'
# The 'wind' ways pressed Win+D: the desktop is put back for the jobs after this one.
DesktopBack 'at the end of gh180-desktop-paste' | Out-Null
GpClean
Remove-Item -Recurse -Force $GpSrc -ErrorAction SilentlyContinue
