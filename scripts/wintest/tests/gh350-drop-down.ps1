# GitHub #350: a drop-down in Settings "closes at once after it is opened, several clicks needed". Every list is
# opened with the mouse at its arrow, with short and long presses, with a hand that moves a little, with the window
# behind another one, with the processor busy, and while the program sends its state again and again. Debug build (the
# page is read by CDP). The report's fault did not show on a test box with WebView2 158: every press left the list open.
trap { PfTrap $_; continue }
#   run.sh --bin target/wintest-bin-debug [--var Plain=1] gh350-drop-down.ps1
# Plain=1: without the page's own look for open lists, as in a WebView2 older than 135 (the browser's own list).
$env:PECOFENCE_WEBVIEW_ARGS = '--remote-debugging-port=9352'
PfStart -Lang 'zh-CN'
Pf settings set featureTips false | Out-Null
[void](PfSettings)
$Win = [G]::FindWindowW($script:PageClass, [NullString]::Value)
$setup = @'
(() => { window.T = null; window.ev = []; const t0 = performance.now();
  const log = (n, e) => ev.push(Math.round(performance.now() - t0) + ' ' + n + (e.newState ? ':' + e.newState : '') + (e.target && e.target.tagName ? ' ' + e.target.tagName + (e.target.id ? '#' + e.target.id : '') : ''));
  for (const n of ['pointerdown','pointerup','click','focusin','focusout']) document.addEventListener(n, e => log(n, e), true);
  for (const n of ['focus','blur','resize','scroll']) window.addEventListener(n, e => { if (e.target === window || e.target === document) log('window ' + n, e); }, true);
  document.addEventListener('toggle', e => log('toggle', e), true);
  const post = window.chrome.webview; post.addEventListener('message', e => log('host ' + (e.data && e.data.type), {}));
  return navigator.userAgent + ' base-select=' + CSS.supports('appearance', 'base-select'); })()
'@
Log "page: $(Js $setup)"
if ($Plain) { Js "(() => { const s = document.createElement('style'); s.textContent = 'select, ::picker(select) { appearance: none !important }'; document.head.append(s); })()" | Out-Null; Log "lists: $(Js "getComputedStyle(document.querySelector('select')).appearance")" }
function Open($i) { return [bool](Js "(() => { const s = window.L[$i]; try { return s.matches(':open'); } catch { return false; } })()") }
function PressAt($x, $y, $hold, $move = 0) {
  [G]::MoveTo($x, $y); Start-Sleep -Milliseconds 120
  [G]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds $hold
  if ($move) { [G]::MoveTo($x + $move, $y + $move) }
  [G]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero)
}
$total = 0; $bad = 0
foreach ($page in 'general', 'peek', 'fences', 'rules', 'tools', 'layout') {
  Case "page $page"
  Js "document.querySelector('[data-page=$page]').click()" | Out-Null; Start-Sleep -Milliseconds 700
  $n = [int](Js "(() => { window.L = [...document.querySelectorAll('select')].filter(s => s.getClientRects().length && !s.disabled && !s.closest('details:not([open])')); return L.length; })()")
  for ($i = 0; $i -lt $n; $i++) {
    Js "L[$i].scrollIntoView({ block: 'center' })" | Out-Null; Start-Sleep -Milliseconds 250
    $name = Js "L[$i].id || L[$i].dataset.bind || L[$i].dataset.fence"
    $r = Js "(() => { const r = L[$i].getBoundingClientRect(); const d = devicePixelRatio; return { x: (r.right - 16) * d, y: (r.top + r.height / 2) * d, h: r.height * d }; })()"
    $o = ClientOrigin $Win
    $x = [int]($o.X + $r.x); $y = [int]($o.Y + $r.y)
    $said = @()
    foreach ($how in @(@(5, 0, 0), @(70, 0, 0), @(180, 0, 0), @(70, 3, 0), @(70, 0, 11), @(70, 0, -11))) {
      Js 'ev.length = 0' | Out-Null
      PressAt $x ($y + $how[2]) $how[0] $how[1]
      Start-Sleep -Milliseconds 60; $a = Open $i; Start-Sleep -Milliseconds 500; $b = Open $i
      $total++
      if (-not $b) { $bad++; $said += "hold $($how[0]) move $($how[1]) dy $($how[2]): 60 ms $a, 560 ms $b [$((Js 'ev.join("; ")'))]" }
      [G]::Press(0x1B); Start-Sleep -Milliseconds 200
      if (Open $i) { [G]::Press(0x1B); Start-Sleep -Milliseconds 200 }
    }
    if ($said) { Log "$page/$name NOT OPEN: $($said -join ' || ')"; Shot "closed-$page-$i" }
  }
  Log "$page : $n lists"
}
Check 'every press at the arrow of a list leaves it open' ($bad -eq 0) "$bad of $total presses"
Case 'the program sends its state while a list opens'
Js "document.querySelector('[data-page=general]').click()" | Out-Null; Start-Sleep -Milliseconds 600
Js "(() => { window.L = [document.querySelector('[data-bind=titleAlign]')]; L[0].scrollIntoView({ block: 'center' }); })()" | Out-Null; Start-Sleep -Milliseconds 300
$r = Js "(() => { const r = L[0].getBoundingClientRect(); const d = devicePixelRatio; return { x: (r.right - 16) * d, y: (r.top + r.height / 2) * d }; })()"
$o = ClientOrigin $Win; $x = [int]($o.X + $r.x); $y = [int]($o.Y + $r.y)
$closed = 0
foreach ($k in 1..6) {
  Js 'ev.length = 0' | Out-Null
  PressAt $x $y 60; Start-Sleep -Milliseconds 150
  Pf settings set rollUp.hoverPeek $(if ($k % 2) { 'false' } else { 'true' }) | Out-Null
  Pf fence create --title "推送$k" --rect "40,$(40 + 60 * $k),200,50" | Out-Null; Start-Sleep -Milliseconds 400
  if (-not (Open 0)) { $closed++; Log "closed by a state of the program: $((Js 'ev.join("; ")'))" }
  [G]::Press(0x1B); Start-Sleep -Milliseconds 250
}
Check 'a state of the program leaves an open list open' ($closed -eq 0) "$closed of 6"
Case 'the same with the processor busy'
$busy = @(1..6 | ForEach-Object { Start-Process powershell.exe -ArgumentList '-NoProfile', '-Command', '$t = Get-Date; while (((Get-Date) - $t).TotalSeconds -lt 75) { }' -WindowStyle Hidden -PassThru })
Start-Sleep -Seconds 3
$closed = 0; $front = 0
foreach ($k in 1..24) {
  $behind = $k % 2
  if ($behind) { [G]::Click(1560, 700); Start-Sleep -Milliseconds 400 }
  Js 'ev.length = 0' | Out-Null
  PressAt $x $y (20 + 10 * ($k % 7)); Start-Sleep -Milliseconds 900
  if (-not (Open 0)) { if ($behind) { $front++ } else { $closed++ }; Log "busy, behind=$behind NOT OPEN: $((Js 'ev.join("; ")'))" }
  [G]::Press(0x1B); Start-Sleep -Milliseconds 300
}
$busy | Stop-Process -Force -ErrorAction SilentlyContinue
Check 'busy: a press leaves the list open' ($closed -eq 0) "$closed of 12"
Check 'busy: the press that brings the window to the front opens the list too' ($front -eq 0) "$front of 12"
Case 'the first press on a window that is behind another one'
$closed = 0
foreach ($k in 1..5) {
  [G]::Click(1560, 700); Start-Sleep -Milliseconds 500
  Js 'ev.length = 0' | Out-Null
  PressAt $x $y 60; Start-Sleep -Milliseconds 700
  if (-not (Open 0)) { $closed++; Log "closed after the activating press: $((Js 'ev.join("; ")'))" } else { Log "open after the activating press: $((Js 'ev.join("; ")'))" }
  [G]::Press(0x1B); Start-Sleep -Milliseconds 250
}
Check 'the press that brings the window to the front opens the list too' ($closed -eq 0) "$closed of 5"
PfQuit
