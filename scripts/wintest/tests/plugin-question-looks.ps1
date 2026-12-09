# The question before a local plugin with many permissions is loaded (the kit's "greedy": 14 rows),
# as it looks at a desktop scale above 100 %, in the Settings window at its first size and at its
# smallest, in the light and the dark colour mode (round 2026-12-07: proved in headless Chromium and
# at 100 % only). A debug build (the page is read over CDP), Chinese interface; a Hyper-V guest for the scale:
#   run-hyperv.sh --vm PF-Win11-2 --scale 150 --bin target/wintest-bin-debug tests/plugin-question-looks.ps1
# For every look: the title, both buttons and the dialog's edges are inside the page; what does not
# fit scrolls (the list of rows, or everything between the title and the buttons when the list would
# keep fewer than three and a half rows: the page's class pl-flat) and the real wheel reaches its end;
# a real click on 取消 closes it.
trap { PfTrap $_; continue }
$Kit = 'C:\pf\kit\assets'
$Lp = 'C:\pf\run\lp'
function PickIn($dlg, $path) {
  [G]::SetForegroundWindow($dlg) | Out-Null; Start-Sleep -Milliseconds 300
  Chord 0x11 0x41; Start-Sleep -Milliseconds 80
  [G]::Type($path); Start-Sleep -Milliseconds 200
  [G]::Press(0x0D); Start-Sleep -Milliseconds 1200
  $b = @(([W]::Buttons($dlg) -split "`n") | Where-Object { $_ -match "`tSelect Folder`t" }) | Select-Object -First 1
  Log "folder picker: $path, button $b"
  if ($b) { $r = ($b -split "`t")[3] -split ','; [G]::Click([int](([int]$r[0] + [int]$r[2]) / 2), [int](([int]$r[1] + [int]$r[3]) / 2)) }
  Start-Sleep -Milliseconds 800
}
function ToolsPage() { $script:Cdp = $null; $ok = PfSettings; PageClick 'nav a[data-page=tools]'; Start-Sleep -Seconds 2; return $ok }
function Back() {
  return Js "(() => { const g = (i) => document.getElementById(i); if (g('plBack').hidden) return null; return { title: g('plTitle').textContent, does: [...document.querySelectorAll('#plDoes li')].map(l => l.textContent) }; })()"
}
function WaitBack($sec = 12) { for ($i = 0; $i -lt $sec * 3; $i++) { $b = Back; if ($b) { return $b }; Start-Sleep -Milliseconds 330 }; return $null }
function LoadFolder([string]$path) {
  PageClick '#plFolder'
  $dlg = WaitWin '#32770' 8
  if ($dlg -eq [IntPtr]::Zero) { return 'no dialog' }
  PickIn $dlg $path
  WaitGoneWin '#32770' 5 | Out-Null
  return 'picked'
}
# Where the question's parts are, in the page's own pixels.
function Fit() {
  return Js "(() => { const r = (e) => e.getBoundingClientRect(), g = (i) => document.getElementById(i), d = r(document.querySelector('.pl-dialog')), l = g('plDoes'), li = [...l.querySelectorAll('li')], last = li.length ? r(li[li.length - 1]) : null, lr = r(l); return { w: innerWidth, h: innerHeight, dpr: devicePixelRatio, light: document.documentElement.classList.contains('light'), dTop: Math.round(d.top), dBottom: Math.round(d.bottom), dLeft: Math.round(d.left), dRight: Math.round(d.right), title: Math.round(r(g('plTitle')).top), cancel: Math.round(r(g('plCancel')).bottom), ok: Math.round(r(g('plOk')).bottom), okRight: Math.round(r(g('plOk')).right), list: l.clientHeight, rows: l.scrollHeight, top: Math.round(l.scrollTop), count: li.length, lastIn: last ? (last.bottom <= lr.bottom + 1 && last.top >= lr.top - 1) : false, pageWide: document.documentElement.scrollWidth, flat: document.querySelector('.pl-dialog').classList.contains('pl-flat'), body: (() => { const b = document.querySelector('.pl-body'), br = r(b), kids = [...b.children].filter(k => !k.hidden), end = kids.length ? r(kids[kids.length - 1]) : null; return { client: b.clientHeight, scroll: b.scrollHeight, top: Math.round(b.scrollTop), endIn: end ? end.bottom <= br.bottom + 1 : false }; })() }; })()"
}
function Look([string]$name) {
  trap { PfTrap $_; continue }
  Case "the question: $name"
  $got = LoadFolder $greedy
  $b = WaitBack
  Start-Sleep -Milliseconds 600
  Shot "question-$name"
  $f = Fit
  Log "$name fit: $(ConvertTo-Json $f -Compress)"
  Check "$name the question shows with its 14 rows" ($b -and @($b.does).Count -ge 14) "picker: $got; title '$($b.title)'; rows $(@($b.does).Count)"
  Check "$name the dialog, its title and both buttons are inside the page" ($f -and $f.dTop -ge 0 -and $f.dLeft -ge 0 -and $f.dRight -le $f.w -and $f.dBottom -le $f.h -and $f.title -ge 0 -and $f.cancel -le $f.h -and $f.ok -le $f.h -and $f.okRight -le $f.w -and $f.pageWide -le $f.w) (ConvertTo-Json $f -Compress)
  Check "$name what does not fit scrolls: the list of rows, or all between the title and the buttons" ($f -and (($f.rows -gt $f.list -and $f.list -ge 20) -or ($f.flat -and $f.body.scroll -gt $f.body.client))) "list $($f.list) px of $($f.rows) px; flat=$($f.flat), body $($f.body.client) px of $($f.body.scroll) px"
  # The real wheel over the list, down to its end.
  $lr = if ($f -and $f.flat) { PageRect '.pl-body' } else { PageRect '#plDoes' }
  if ($lr) { foreach ($k in 1..6) { Wheel $lr.cx $lr.cy -3; Start-Sleep -Milliseconds 250 } }
  Start-Sleep -Milliseconds 500
  $f2 = Fit
  Shot "question-$name-end"
  Check "$name the real wheel reaches the end of what scrolls" ($f2 -and (($f2.top -gt 0 -and $f2.lastIn) -or ($f2.flat -and $f2.body.top -gt 0 -and $f2.body.endIn))) "list at $($f2.top) px of $($f2.rows - $f2.list), last row inside=$($f2.lastIn); flat=$($f2.flat), body at $($f2.body.top) px of $($f2.body.scroll - $f2.body.client), its end inside=$($f2.body.endIn)"
  PageClick '#plCancel'
  Start-Sleep -Seconds 1
  Check "$name a real click on 取消 closes the question" (-not (Back)) ''
}

Case 'setup'
CloseWindows
if (-not $PfDebugBuild) { Check 'a debug build (CDP on the page)' $false $PfBin; return }
New-Item -ItemType Directory -Force "$Lp\greedy" | Out-Null
Copy-Item "$Kit\local-load\greedy\*" "$Lp\greedy" -Force
$greedy = "$Lp\greedy"
$env:PECOFENCE_WEBVIEW_ARGS = '--remote-debugging-port=9352'
PfStart -Lang zh-CN
$dpi = (Get-ItemProperty 'HKCU:\Control Panel\Desktop\WindowMetrics' -ErrorAction SilentlyContinue).AppliedDPI
Log "scale: AppliedDPI $dpi; screen $([G]::GetSystemMetrics(0))x$([G]::GetSystemMetrics(1))"
foreach ($mode in 'light', 'dark') {
  Pf settings set theme $mode | Out-Null
  Start-Sleep -Seconds 1
  $ok = ToolsPage
  $h = [G]::FindWindowW('PecoFence.Settings', [NullString]::Value)
  # The window opens at the size it was closed with: the first look of every mode is at the size
  # the window had when it first opened.
  $r = Rect $h
  if ($script:First) { [L]::MoveWindow($h, $script:First.L, $script:First.T, $script:First.R - $script:First.L, $script:First.B - $script:First.T, $true) | Out-Null; Start-Sleep -Seconds 1; $r = Rect $h } else { $script:First = $r }
  Log "$mode first size: window $($r.R - $r.L)x$($r.B - $r.T) at $($r.L),$($r.T); page light=$(Js "document.documentElement.classList.contains('light')")"
  Look "$mode-first-size-$dpi"
  # The smallest the window goes: Windows keeps it at its minimum track size.
  [L]::MoveWindow($h, 40, 30, 100, 100, $true) | Out-Null
  Start-Sleep -Seconds 1
  $r = Rect $h
  Log "$mode smallest: window $($r.R - $r.L)x$($r.B - $r.T)"
  Js "document.getElementById('plugins').scrollIntoView({ block: 'start' })" | Out-Null
  Look "$mode-smallest-$dpi"
  CloseWindows
  Start-Sleep -Seconds 1
}
Remove-Item Env:\PECOFENCE_WEBVIEW_ARGS -ErrorAction SilentlyContinue
