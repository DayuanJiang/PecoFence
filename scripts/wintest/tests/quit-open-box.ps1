# PecoFence is asked to close while a box that takes typing is open, and ends: a fence title's
# name box, an icon's name box (F2), a light plugin's one-line box, its box of several lines, its
# number box (each typed in on the fence itself, and as the popup that the setting tools.ownEditor
# off brings back), its calendar flyout, Windows' date picker (as a date opens while a screen reader
# runs) and its colour dialog, a note's editor and a fence's filter box.
# The request is the one Windows makes of a program at the end of the session and when an
# installer or an update of the package wants it closed (WM_QUERYENDSESSION, WM_ENDSESSION), which
# is also the kit's PfQuit; the tray's 退出 takes the keyboard from the box first, which closes it.
# Before: with the filter box open (0.4.0 to 0.5.6), and in the builds of 0.5.7 with any name box
# or plugin box, the process stayed for 90 s without a window and then ended with 0xC0000409.
#   --var Kinds=title,item,line,lines,number,line-popup,lines-popup,number-popup,date,picker,colour,note,filter   (default: all of them)
#   --var How=session|logoff|tray   (default session; logoff: the session itself ends)
if (-not $Kinds) { $Kinds = 'title,item,line,lines,number,line-popup,lines-popup,number-popup,date,picker,colour,note,filter' }
if (-not $How) { $How = 'session' }
$Assets = 'C:\pf\kit\assets\plugin-inputs'
function QCells($title) {
  $v = DumpVal (DumpOf $title 6) 'script_cells'
  if (-not $v -or $v -eq '-') { return @() }
  return @($v -split ';' | ForEach-Object { $pair = $_ -split ':'; $n = $pair[1] -split ','
    [pscustomobject]@{ i = [int]$pair[0]; l = [double]$n[0]; t = [double]$n[1]; r = [double]$n[2]; b = [double]$n[3] } })
}
# A fence of the kit's test plugin $id, and a click in the middle of its cell $i.
function QPlugin($title, $rect, $id, $i) {
  PfPluginFence $title $rect $id | Out-Null
  Start-Sleep -Seconds 5
  $w = DumpOf $title 6
  $c = @(QCells $title | Where-Object { $_.i -eq $i }) | Select-Object -First 1
  if (-not $c) { Log "no cell $i in $title"; return }
  $x = [int]($w.l + [double](DumpVal $w 'content_x') + ($c.l + $c.r) / 2); $y = [int]($w.t + [double](DumpVal $w 'content_y') + ($c.t + $c.b) / 2)
  [G]::MoveTo($x, $y); Start-Sleep -Milliseconds 300; [G]::Click($x, $y); Start-Sleep -Milliseconds 800
}
function QOpen($cls, $sec = 5) { return ((WaitWin $cls $sec) -ne [IntPtr]::Zero) }
# A plugin's box is open on the fence $title itself (the dump names its row), with no popup.
function QOwn($title) { return ([bool](DumpVal (DumpOf $title 6) 'box') -and [G]::FindWindowW('PecoFence.Rename', [NullString]::Value) -eq [IntPtr]::Zero) }
# Opens the box of $kind and types into it; whether it is open.
function QBox($kind) {
  trap { PfTrap $_; continue }
  switch ($kind) {
    'title' {
      # A rectangle drawn on the desktop and 新建栅栏: the new fence opens with its name box.
      $r = FreeRect 320 240 1040 420
      [G]::MoveTo($r[0], $r[1]); Start-Sleep -Milliseconds 200; MDown; Start-Sleep -Milliseconds 200
      Glide $r[0] $r[1] $r[2] $r[3] 14 30
      Start-Sleep -Milliseconds 300; MUp; Start-Sleep -Milliseconds 700
      $or = Rect ([G]::FindWindowW('PecoFence.MarqueeOffer', [NullString]::Value))
      [G]::Click($or.R - 40, [int](($or.T + $or.B) / 2))
      $o = QOpen 'PecoFence.Rename' 6; [G]::Type('abc'); Start-Sleep -Milliseconds 300; return $o
    }
    'item' {
      DeskFile 'qb report.txt' | Out-Null
      Pf fence create --title Files --rect '300,120,420,300' | Out-Null
      Start-Sleep -Seconds 2
      Pf item move (Join-Path $PfDesk 'qb report.txt') --to Files | Out-Null
      Start-Sleep -Seconds 2
      $p = CellPt 'Files' 0
      [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 400
      [G]::Press(0x71); $o = QOpen 'PecoFence.Rename' 5; [G]::Type('abc'); Start-Sleep -Milliseconds 300; return $o
    }
    'line' { QPlugin 'Inputs' '60,20,420,420' 'inputs' 500; $o = QOwn 'Inputs'; [G]::Type('abc'); Start-Sleep -Milliseconds 300; return $o }
    'lines' { QPlugin 'Inputs' '60,20,420,420' 'inputs' 600; $o = QOwn 'Inputs'; [G]::Type('abc'); Start-Sleep -Milliseconds 300; return $o }
    'number' { QPlugin 'Controls' '60,20,340,330' 'controls' 400; $o = QOwn 'Controls'; [G]::Type('37'); Start-Sleep -Milliseconds 300; return $o }
    'line-popup' { QPlugin 'Inputs' '60,20,420,420' 'inputs' 500; $o = QOpen 'PecoFence.Rename' 3; [G]::Type('abc'); Start-Sleep -Milliseconds 300; return $o }
    'lines-popup' { QPlugin 'Inputs' '60,20,420,420' 'inputs' 600; $o = QOpen 'PecoFence.Rename' 3; [G]::Type('abc'); Start-Sleep -Milliseconds 300; return $o }
    'number-popup' { QPlugin 'Controls' '60,20,340,330' 'controls' 400; $o = QOpen 'PecoFence.Rename' 3; [G]::Type('37'); Start-Sleep -Milliseconds 300; return $o }
    'colour' { QPlugin 'Controls' '60,20,340,330' 'controls' 500; return (QOpen '#32770' 6) }
    'date' { QPlugin 'Dates' '60,20,340,170' 'dates' 0; $o = QOpen 'PecoFence.Flyout' 5; Start-Sleep -Milliseconds 500; return $o }
    'picker' {
      # Windows' picker opens while a screen reader runs: the steps say that one does (the
      # flag is taken back at the end of the case).
      [G]::SystemParametersInfoW(0x47, 1, [NullString]::Value, 2) | Out-Null
      QPlugin 'Dates' '60,20,340,170' 'dates' 0; $o = QOpen 'PecoFence.Rename' 5; Start-Sleep -Milliseconds 500; return $o
    }
    'note' {
      Pf fence create --tool note --title Note --text 'first line' --rect '300,120,380,260' | Out-Null
      Start-Sleep -Seconds 2
      [G]::Click(300 + 190, 120 + 150); Start-Sleep -Milliseconds 600
      $o = QOpen 'PecoFence.NoteEdit' 5; [G]::Type('abc'); Start-Sleep -Milliseconds 300; return $o
    }
    'filter' {
      $d = "$PfRun\papers"; New-Item -ItemType Directory -Force $d | Out-Null
      foreach ($n in 'abc one.txt', 'abd two.txt', 'xyz three.txt') { Set-Content -LiteralPath "$d\$n" -Value 'x' -Encoding ASCII }
      Pf fence create --portal $d --title 'Papers' --rect '300,160,420,220' | Out-Null
      Start-Sleep -Seconds 2
      # The fence gets the keyboard (a click on its empty lower part), then Ctrl+F.
      [G]::Click(300 + 420 - 40, 160 + 220 - 30); Start-Sleep -Milliseconds 500
      Chord 0x11 0x46; Start-Sleep -Milliseconds 700
      $o = QOpen 'PecoFence.Filter' 4; [G]::Type('ab'); Start-Sleep -Milliseconds 500; return $o
    }
  }
  return $false
}
CloseWindows
foreach ($p in 'inputs', 'controls', 'dates') { PfPlacePlugin "$Assets\$p" $p }
foreach ($kind in ($Kinds -split ',')) {
  Case "$kind open, then asked to close ($How)"
  PfStart -Lang zh-CN -Script (DumpScript 400 30 3000)
  Pf settings set tools.enabled true | Out-Null
  # (The kinds named -popup: the small window with Windows' edit control, the setting off.)
  Pf settings set tools.ownEditor $(if ($kind -like '*-popup') { 'false' } else { 'true' }) | Out-Null
  Pf settings set featureTips false | Out-Null
  ClearFences | Out-Null
  ClearPfNotices
  Start-Sleep -Seconds 1
  $open = QBox $kind
  Check "$($kind): it is open" $open "the window in front: $(Fg)"
  Shot "open-$kind"
  # The handle is taken now: the exit code is read from it after the end.
  $proc = Get-Process pecofence | Select-Object -First 1; $null = $proc.Handle
  $sw = [Diagnostics.Stopwatch]::StartNew()
  if ($How -eq 'tray') {
    $picked = TrayPick '^(退出|Quit|Exit)'
  } else {
    # lParam: ENDSESSION_CLOSEAPP (this program alone is to close) or ENDSESSION_LOGOFF.
    $l = if ($How -eq 'logoff') { [IntPtr]2147483648 } else { [IntPtr]1 }
    $h = [G]::FindWindowW('PecoFence.Control', [NullString]::Value); $r = [IntPtr]::Zero
    [G]::SendMessageTimeoutW($h, 0x11, [IntPtr]0, $l, 2, 5000, [ref]$r) | Out-Null
    [G]::SendMessageTimeoutW($h, 0x16, [IntPtr]1, $l, 2, 5000, [ref]$r) | Out-Null
  }
  $ended = $proc.WaitForExit([math]::Max(1, 5000 - [int]$sw.ElapsedMilliseconds))
  $ms = $sw.ElapsedMilliseconds
  $code = if ($ended) { '0x{0:X8}' -f $proc.ExitCode } else { 'none: it still runs' }
  Check "$($kind): PecoFence ended within 5 s, with exit code 0" ($ended -and $proc.ExitCode -eq 0) "$(if ($ended) { 'ended' } else { 'still running' }) $ms ms after it was asked; exit code $code; threads left: $(if (-not $ended) { (Get-Process -Id $proc.Id -ErrorAction SilentlyContinue).Threads.Count })"
  if (-not $ended) { PfQuit }
  if ($kind -eq 'picker') { [G]::SystemParametersInfoW(0x47, 0, [NullString]::Value, 2) | Out-Null }
  [G]::Press(0x1B); Start-Sleep -Milliseconds 300
  Get-ChildItem -LiteralPath $PfDesk -Filter 'qb *' -ErrorAction SilentlyContinue | Remove-Item -Force -ErrorAction SilentlyContinue
}
