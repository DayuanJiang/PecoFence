# scripts/wintest/page.ps1: the settings page (WebView2) over CDP, loaded by lib.ps1. UI Automation
# sees none of the page on the box: start a debug build with
# $env:PECOFENCE_WEBVIEW_ARGS = '--remote-debugging-port=9352', read rects and state with Js, click
# with the real pointer. $PfDebugBuild tells the two builds apart.

# Whether the build under test is a debug build (only those honour PECOFENCE_WEBVIEW_ARGS).
function IsDebugBuild() { return [Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes("$PfBin\pecofence.exe")).Contains('PECOFENCE_WEBVIEW_ARGS') }

# The window whose page Js and PageRect reach: the settings, or the smart fence editor (its page
# is the settings page in an editor-only mode, titled 'PecoFence smart fence editor').
$script:PageClass = 'PecoFence.Settings'
# CDP: connects to the settings page of a debug build started with
# PECOFENCE_WEBVIEW_ARGS=--remote-debugging-port=9352 (-Editor: the smart fence editor's page;
# -Url: the page whose address is like it, a web plugin's); $true when connected.
# The settings page is known by its title, "PecoFence" and the word for settings, in the order
# of the language ("PecoFence-Einstellungen", "Paramètres PecoFence"). It is loaded
# from a text, so its address is about:blank, and so is the address of a web plugin's page
# before that page has begun to load. Taken as "the first page that is not at a plugin's
# address", the steps got a plugin's blank page when they asked in the moment after a start in
# which the settings page had not begun to load (plugin-local-load, 2026-12-06: no element of
# the settings page for 20 s). The title is there once the page's own text is.
function CdpOpen($port = 9352, $sec = 30, [switch]$Editor, [string]$Url = '') {
  if ($script:Cdp) { try { $script:Cdp.Dispose() } catch { }; $script:Cdp = $null }
  for ($i = 0; $i -lt $sec * 4; $i++) {
    try {
      $list = (New-Object Net.WebClient).DownloadString("http://127.0.0.1:$port/json") | ConvertFrom-Json
      $page = @($list | Where-Object { $_.type -eq 'page' -and $(if ($Url) { $_.url -like $Url } elseif ($Editor) { $_.title -eq 'PecoFence smart fence editor' } else { $_.url -notlike 'pecofence-plugin://*' -and $_.title -like '*PecoFence*' -and $_.title -ne 'PecoFence smart fence editor' }) }) | Select-Object -First 1
      if ($page) {
        $ws = New-Object Net.WebSockets.ClientWebSocket
        $ws.ConnectAsync([Uri]$page.webSocketDebuggerUrl, [Threading.CancellationToken]::None).Wait(10000) | Out-Null
        if ($ws.State -eq 'Open') {
          $script:Cdp = $ws; $script:CdpN = 0
          $script:PageClass = if ($Editor) { 'PecoFence.SmartEditor' } else { 'PecoFence.Settings' }
          Log "cdp connected: $($page.title) $($page.webSocketDebuggerUrl)"
          # The list names a page by the address it is going to, and its document is the blank one until
          # the first file of that address is in: a web plugin's index.html is read on a thread (80 ms on a
          # new box, as long as Windows keeps the file's open waiting), and a step that asked the blank
          # document for an element of the page got an exception (web-plugin-A, 2026-12-19). The document
          # is waited for.
          if ($Url) { for ($j = 0; $j -lt 150 -and "$(Js 'location.href')" -notlike $Url; $j++) { Start-Sleep -Milliseconds 100 } }
          return $true
        }
      }
    } catch { Log "cdp: $($_.Exception.Message)"; Start-Sleep -Milliseconds 750 }
    Start-Sleep -Milliseconds 250
  }
  return $false
}

# Value of a JavaScript expression in the page (through JSON); throws on a page exception.
function Js([string]$expr) {
  $script:CdpN++
  $id = $script:CdpN
  $body = @{ id = $id; method = 'Runtime.evaluate'; params = @{ expression = "JSON.stringify({ v: ($expr) })"; returnByValue = $true } } | ConvertTo-Json -Depth 5 -Compress
  $bytes = [Text.Encoding]::UTF8.GetBytes($body)
  $none = [Threading.CancellationToken]::None
  $script:Cdp.SendAsync((New-Object 'ArraySegment[byte]' -ArgumentList (, $bytes)), [Net.WebSockets.WebSocketMessageType]::Text, $true, $none).Wait()
  while ($true) {
    $ms = New-Object IO.MemoryStream
    $buf = New-Object byte[] 65536
    do {
      $r = $script:Cdp.ReceiveAsync((New-Object 'ArraySegment[byte]' -ArgumentList (, $buf)), $none).Result
      $ms.Write($buf, 0, $r.Count)
    } while (-not $r.EndOfMessage)
    $resp = [Text.Encoding]::UTF8.GetString($ms.ToArray()) | ConvertFrom-Json
    if ($resp.id -eq $id) { break }
  }
  if ($resp.result.exceptionDetails) { throw "page exception: $($resp.result.exceptionDetails.exception.description)" }
  $s = $resp.result.result.value
  if (-not $s) { return $null }
  return ($s | ConvertFrom-Json).v
}
# The expression's value once it is truthy, asked five times a second for $sec seconds. A page
# exception inside the wait counts as "not yet": the document may not be the page's own yet
# (about:blank, whose readyState is "complete", while a web plugin's files are read), and
# document.getElementById('list').children throws there. When the wait runs out and its last
# try threw, that exception is thrown, so a real fault in the expression is still told.
function JsWait([string]$expr, $sec = 10) {
  $last = $null
  for ($i = 0; $i -lt $sec * 5; $i++) {
    $last = $null; $v = $null
    try { $v = Js $expr } catch {
      $last = "$($_.Exception.Message)"
      if ($last -notlike 'page exception:*') { throw }
    }
    if ($v) { return $v }
    Start-Sleep -Milliseconds 200
  }
  if ($last) { throw "$last (at the last try of a wait of $sec s)" }
  return $v
}

# Screen rect of the i-th element matching a CSS selector (scrolled into view when outside);
# cx/cy = centre, client = the centre relative to the window's client origin.
function PageRect([string]$sel, [int]$i = 0) {
  $q = $sel | ConvertTo-Json
  $r = Js "(() => { const e = document.querySelectorAll($q)[$i]; if (!e) return null; let b = e.getBoundingClientRect(); if (b.top < 0 || b.bottom > innerHeight) { e.scrollIntoView({ block: 'center', behavior: 'instant' }); b = e.getBoundingClientRect(); } const d = devicePixelRatio; return { x: b.left * d, y: b.top * d, w: b.width * d, h: b.height * d }; })()"
  if (-not $r) { return $null }
  $o = ClientOrigin ([G]::FindWindowW($script:PageClass, [NullString]::Value))
  return @{ x = [int]($o.X + $r.x); y = [int]($o.Y + $r.y); w = [int]$r.w; h = [int]$r.h
    cx = [int]($o.X + $r.x + $r.w / 2); cy = [int]($o.Y + $r.y + $r.h / 2); client = "$([int]($r.x + $r.w / 2)),$([int]($r.y + $r.h / 2))" }
}
# A real click on the i-th element matching a selector ($dx: that far from its left edge).
function PageClick([string]$sel, [int]$i = 0, $dx = $null) {
  $r = PageRect $sel $i
  if (-not $r) { throw "no element $sel [$i]" }
  $x = if ($null -ne $dx) { $r.x + $dx } else { $r.cx }
  [G]::Click($x, $r.cy); Start-Sleep -Milliseconds 350
  Log "click $sel [$i] at $x,$($r.cy) (client $($r.client))"
}
# Click into a text box, select all and type (an empty text deletes what is there).
function PageType([string]$sel, [string]$text, [int]$i = 0) {
  PageClick $sel $i
  Chord 0x11 0x41; Start-Sleep -Milliseconds 80
  if ($text -eq '') { [G]::Press(0x2E) } else { [G]::Type($text) }
  Start-Sleep -Milliseconds 250
}
# Picks an option of a <select> by keyboard: a click on its label's caption, then arrow keys.
# On the WebView2 runtimes of the older boxes that click focuses the closed list (a click on the
# select itself opens a popup whose keys proved unreliable). WebView2 158.0.4370.45 (a box made
# 2026-11-26) opens the list on that click, with the keyboard in it, and every PagePick failed
# with "did not focus": there the same keys walk the open list and Enter takes the choice.
function PagePick([string]$sel, [string]$value, [int]$i = 0) {
  $q = $sel | ConvertTo-Json; $vq = $value | ConvertTo-Json
  $ix = Js "(() => { const s = document.querySelectorAll($q)[$i]; return s ? [s.selectedIndex, [...s.options].findIndex(o => o.value === $vq)] : null; })()"
  if (-not $ix -or $ix[1] -lt 0) { throw "no option $value in $sel [$i]" }
  PageRect $sel $i | Out-Null
  $lab = Js "(() => { const l = document.querySelectorAll($q)[$i].closest('label'); if (!l) return null; const b = l.getBoundingClientRect(), d = devicePixelRatio; return { x: (b.left + 6) * d, y: (b.top + 6) * d }; })()"
  if (-not $lab) { throw "no label around $sel [$i]" }
  $o = ClientOrigin ([G]::FindWindowW($script:PageClass, [NullString]::Value))
  [G]::Click([int]($o.X + $lab.x), [int]($o.Y + $lab.y)); Start-Sleep -Milliseconds 300
  # `:open` is unknown to the older runtimes, where the list stays closed.
  $st = Js "(() => { const s = document.querySelectorAll($q)[$i]; let open = false; try { open = s.matches(':open'); } catch (e) {} return { focused: document.activeElement === s, open: open }; })()"
  if (-not $st.focused -and -not $st.open) { throw "a click on the caption neither focused nor opened $sel [$i]" }
  $n = $ix[1] - $ix[0]
  $vk = if ($n -gt 0) { 0x28 } else { 0x26 }
  for ($k = 0; $k -lt [Math]::Abs($n); $k++) { [G]::Press($vk); Start-Sleep -Milliseconds 80 }
  if ($st.open) { Start-Sleep -Milliseconds 150; [G]::Press(0x0D) }
  Start-Sleep -Milliseconds 250
  $now = Js "document.querySelectorAll($q)[$i].value"
  if ($now -ne $value) { throw "picked '$now' instead of '$value' in $sel [$i]" }
}
# ---- Settings › 栅栏: which fence the page edits. The fences are a list beside the settings
# (#fenceList, a row per fence) and, in a window too narrow for the list, a drop-down
# (#fenceSel); a build before the list has the drop-down alone. The steps go through these
# helpers, which hold for all three.
# Whether the list of fences shows.
function FenceListShown() { return [bool](Js "(() => { const l = document.getElementById('fenceList'); return !!l && l.getClientRects().length > 0; })()") }
# The fences the page offers, in its order, each with id and label. The label is the fence's
# name and, in brackets, what the page says about it (a tab's group, a folder fence, 空，已隐藏,
# its virtual desktops): the name a screen reader hears for the row, or the drop-down's entry.
function PageFences() { return @(Js "(() => { const l = document.getElementById('fenceList'); const rows = l && l.getClientRects().length ? [...l.querySelectorAll('.fence-row:not(.all)')] : []; return rows.length ? rows.map(r => ({ id: r.dataset.id, label: r.getAttribute('aria-label') })) : [...document.querySelectorAll('#fenceSel option')].filter(o => !o.disabled).map(o => ({ id: o.value, label: o.textContent })); })()") }
# The id of the one fence the page edits ('' while several are edited together).
function PickedFence() { return "$(Js "document.getElementById('fenceSel').value")" }
# Edits one fence alone, the way the page does it: the page's click on the fence's row, or the
# drop-down's change where the list does not show. $id: the fence's id, or with -Label a text
# its label contains. -Page shows the page 栅栏 first. Returns the id the page then edits
# ($null with -Label when no fence has that text).
function PickFence([string]$id, [switch]$Label, [switch]$Page) {
  if ($Page) { Js "(() => { document.querySelector('nav a[data-page=fences]').click(); return true; })()" | Out-Null }
  if ($Label) {
    $id = "$((PageFences | Where-Object { "$($_.label)".Contains($id) } | Select-Object -First 1).id)"
    if (-not $id) { return $null }
  }
  $q = $id | ConvertTo-Json
  Js "(() => { const l = document.getElementById('fenceList'), row = l && l.getClientRects().length ? [...l.querySelectorAll('.fence-row')].find(r => r.dataset.id === $q) : null; if (row) row.click(); else { const s = document.getElementById('fenceSel'); s.value = $q; s.dispatchEvent(new Event('change', { bubbles: true })); } return true; })()" | Out-Null
  return (PickedFence)
}
# The settings page's message bar: { on, error, text }.
function PageToast() { return Js "(() => { const e = document.getElementById('toast'); return { on: e.classList.contains('on'), error: e.classList.contains('error'), text: document.getElementById('toastText').textContent }; })()" }

# Opens Settings (pecofence-cli settings open-ui) and, on a debug build, connects over CDP.
function PfSettings([string]$ReadyJs = 'true') {
  Pf settings open-ui | Out-Null
  $h = WaitWin 'PecoFence.Settings' 30
  if ($h -eq [IntPtr]::Zero) { return $false }
  if (-not $PfDebugBuild) { Start-Sleep -Seconds 6; return $true }
  if (-not (CdpOpen)) { return $false }
  # The window's frame is on screen before its page: the document may not be there yet, and
  # the browser comes into the frame a frame or two after the page is ready.
  $ok = [bool](JsWait "!!document.documentElement && document.documentElement.classList.contains('ready') && ($ReadyJs)" 20)
  Start-Sleep -Milliseconds 150
  # Which WebView2 runs the page, once per job: its version decides how the page takes input.
  if (-not $script:PageRuntimeLogged) { $script:PageRuntimeLogged = $true; Log "settings page runtime: $("$(Js 'navigator.userAgent')" -replace '^.*(Edg/[0-9.]+).*$', '$1')" }
  return $ok
}

# The smart fence editor's window once it is open and, on a debug build, its page over CDP
# (shown: the host shows the window when the page is ready); [IntPtr]::Zero when it did not open.
function EditorWin($sec = 20) {
  $h = WaitWin 'PecoFence.SmartEditor' $sec
  if ($h -eq [IntPtr]::Zero -or -not $PfDebugBuild) { return $h }
  if (-not (CdpOpen -Editor)) { return [IntPtr]::Zero }
  if (-not (JsWait "!!document.querySelector('#seWindow .se-row')" 15)) { return [IntPtr]::Zero }
  # The browser comes into the window's frame a few frames after the page has its rows.
  Start-Sleep -Milliseconds 150
  return $h
}
# How many editor windows are shown (there is at most one).
function EditorCount() { return @([W]::Tops('PecoFence.SmartEditor')).Count }

$PfDebugBuild = IsDebugBuild
