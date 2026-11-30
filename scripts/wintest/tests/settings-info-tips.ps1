# 设置窗口的说明文字 (the owner's choice of 2026-11-30): a row of the settings page shows no line of
# text under its title any more; an info mark after the title shows the line as a tip. In the real
# window (WebView2), with the real pointer and keyboard, on 常规 and 栅栏, in 简体中文 and Deutsch,
# light and dark:
#   a page shows no such line, and its rows have marks
#   the pointer on a mark shows the row's line, off the row and inside the window; it goes when
#   the pointer leaves
#   a click on the mark pins the tip while the pointer is elsewhere; a click elsewhere closes it
#   Tab to the row's control shows the tip (no mark is a Tab stop); Esc closes it
#   a click into a text box shows no tip, the focus a key brings there does, typing closes it
#   the mark after a title that ends in a full-width mark is as near the text as on other rows
# A debug build (the page is read over CDP), about 5 minutes:
#   run.sh --bin target/wintest-bin-debug scripts/wintest/tests/settings-info-tips.ps1
# At 150 %: start the box's session with WINTEST_SCALE=150 (box.sh up) and add --var Scale=150
# (it only names the pictures; the window is then lower than its 660 DIPs).
$env:PECOFENCE_WEBVIEW_ARGS = '--remote-debugging-port=9352'
trap { PfTrap $_; continue }
if (-not (Get-Variable Scale -ErrorAction SilentlyContinue)) { $Scale = '100' }
# The tip that shows now: its text, its row's line, and where it is.
function TipNow() {
  return Js "(() => { const tip = document.getElementById('infoTip'), m = document.querySelector('.info.open'); if (!tip || !m || !tip.classList.contains('on')) return { on: false, title: '', text: '', line: '', apart: false, inside: false }; const p = tip.getBoundingClientRect(), c = m.closest('.card').getBoundingClientRect(); return { on: getComputedStyle(tip).visibility === 'visible', title: m.previousElementSibling.textContent, text: tip.textContent, line: m.nextElementSibling.textContent, apart: p.bottom <= c.top || p.top >= c.bottom, inside: p.left >= 0 && p.top >= 0 && p.right <= innerWidth && p.bottom <= innerHeight, box: [p.left, p.top, p.right, p.bottom].map(Math.round).join(' '), win: innerWidth + 'x' + innerHeight + ' at ' + devicePixelRatio }; })()"
}
function TipGood($t) { return ($t.on -and $t.text -eq $t.line -and "$($t.text)".Length -ge 10 -and $t.apart -and $t.inside) }
function WinShot($name) { $w = Rect ([G]::FindWindowW('PecoFence.Settings', [NullString]::Value)); Crop $name $w.L $w.T ($w.R - $w.L) ($w.B - $w.T) | Out-Null }
function TipRound($lang, $mode) {
  trap { PfTrap $_; continue }
  $tag = "$lang $mode"
  PfStart -Lang $lang
  Start-Sleep -Seconds 5
  Pf settings set theme $mode | Out-Null
  Check "$tag, the settings page is reached" (PfSettings)
  foreach ($pg in @(@('general', '[data-bind=showTrayIcon]'), @('fences', '#fenceTitleOnHover'))) {
    $page = $pg[0]; $ctl = $pg[1] | ConvertTo-Json; $mark = ".card:has($($pg[1])) .info"
    Js "(() => { document.querySelector('nav a[data-page=$page]').click(); return true; })()" | Out-Null
    Start-Sleep -Milliseconds 700
    $n = Js "(() => { const p = document.querySelector('section.page.on'); return { page: p.id, lines: [...p.querySelectorAll('.card .s.more')].filter(s => s.offsetHeight).length, marks: [...p.querySelectorAll('.card .info')].filter(m => m.offsetWidth).length, stops: [...document.querySelectorAll('.info')].filter(m => m.tabIndex >= 0).length, name: p.querySelector('.info').getAttribute('aria-label'), mode: document.documentElement.classList.contains('light') ? 'light' : 'dark' }; })()"
    Check "$tag, $page, no line of text under a title, the rows have marks, no mark is a Tab stop" ($n.page -eq "page-$page" -and $n.lines -eq 0 -and $n.marks -ge 15 -and $n.stops -eq 0 -and $n.mode -eq $mode) "$($n | ConvertTo-Json -Compress)"
    $r = PageRect $mark
    $away = PageRect '.brand-mark'
    [G]::MoveTo($r.cx, $r.cy); Start-Sleep -Milliseconds 800
    $t = TipNow
    Check "$tag, $page, the pointer on the mark shows the row's line, off its row and inside the window" (TipGood $t) "$($t | ConvertTo-Json -Compress)"
    WinShot "tip-hover-$page-$lang-$mode-$Scale"
    [G]::MoveTo($away.cx, $away.cy); Start-Sleep -Milliseconds 500
    Check "$tag, $page, the tip goes when the pointer leaves the mark" (-not (TipNow).on)
    [G]::Click($r.cx, $r.cy); Start-Sleep -Milliseconds 300
    [G]::MoveTo($away.cx, $away.cy); Start-Sleep -Milliseconds 500
    $t = TipNow
    Check "$tag, $page, a click on the mark keeps the tip while the pointer is elsewhere" (TipGood $t) "$($t | ConvertTo-Json -Compress)"
    [G]::Click($away.cx, $away.cy); Start-Sleep -Milliseconds 400
    Check "$tag, $page, a click elsewhere closes it" (-not (TipNow).on)
    # The keyboard: the focus goes to the row's control and one stop on, Shift+Tab brings it back.
    Js "(() => { document.querySelector($ctl).focus(); return true; })()" | Out-Null
    [G]::Press(0x09); Start-Sleep -Milliseconds 250
    Chord 0x10 0x09; Start-Sleep -Milliseconds 600
    $f = Js "(() => { const a = document.activeElement; return { on: a === document.querySelector($ctl), ring: a.matches(':focus-visible') }; })()"
    $t = TipNow
    Check "$tag, $page, Tab to the row's control shows the row's line" ($f.on -and $f.ring -and (TipGood $t)) "focus $($f | ConvertTo-Json -Compress) tip $($t | ConvertTo-Json -Compress)"
    WinShot "tip-focus-$page-$lang-$mode-$Scale"
    [G]::Press(0x1B); Start-Sleep -Milliseconds 400
    Check "$tag, $page, Esc closes it" (-not (TipNow).on)
  }
  # A text box: a click into it is for typing and shows no tip; the focus a key brings there does.
  Js "(() => { document.querySelector('nav a[data-page=layout]').click(); return true; })()" | Out-Null
  Start-Sleep -Milliseconds 700
  $r = PageRect '#snapName'
  [G]::Click($r.cx, $r.cy); Start-Sleep -Milliseconds 500
  $f = Js "(() => { const a = document.activeElement; return { id: a.id, ring: a.matches(':focus-visible') }; })()"
  Check "$tag, a click into the text box of 把当前布局存为快照 shows no tip" ($f.id -eq 'snapName' -and -not (TipNow).on) "focus $($f | ConvertTo-Json -Compress)"
  [G]::Press(0x09); Start-Sleep -Milliseconds 250
  Chord 0x10 0x09; Start-Sleep -Milliseconds 600
  $f = Js "document.activeElement.id"
  $t = TipNow
  Check "$tag, Shift+Tab back into the text box shows its row's line" ($f -eq 'snapName' -and (TipGood $t)) "focus $f tip $($t | ConvertTo-Json -Compress)"
  [G]::Type('a'); Start-Sleep -Milliseconds 400
  Check "$tag, typing closes it" (-not (TipNow).on)
  # A title that ends in a full-width mark (）？) ends in that mark's blank half: the info mark
  # stands as near the text as after a plain title (the blank is measured in the title's font).
  if ($lang -eq 'zh-CN') {
    # The distance from the end of a title's text to its mark, on the page that shows now.
    $gapJs = "(sel) => { const pen = document.createElement('canvas').getContext('2d'); const m = document.querySelector(sel).closest('.card').querySelector('.info'), t = m.previousElementSibling, last = t.textContent.slice(-1); pen.font = getComputedStyle(t).font; const w = pen.measureText(last); const blank = /[　-〿＀-･]/.test(last) ? w.width - w.actualBoundingBoxRight : 0; const r = [...t.getClientRects()].pop(); return Math.round((m.getBoundingClientRect().left - (r.right - blank)) * 10) / 10; }"
    Js "(() => { document.querySelector('nav a[data-page=peek]').click(); return true; })()" | Out-Null
    Start-Sleep -Milliseconds 700
    $c = PageRect '.card:has([data-bind="tools.everything"])'
    $wide = Js "($gapJs)('[data-bind=\'tools.everything\']')"; $plain = Js "($gapJs)('[data-bind=\'peek.dim\']')"
    Check "$tag, the mark after （Everything） is as near the text as after a plain title" ([math]::Abs($wide - $plain) -le 1.5 -and $plain -ge 3) "after （Everything） $wide px, after a plain title $plain px"
    if ($c) { Crop "gap-everything-$mode-$Scale" $c.x $c.y $c.w $c.h | Out-Null }
    Js "(() => { document.querySelector('nav a[data-page=about]').click(); return true; })()" | Out-Null
    Start-Sleep -Milliseconds 700
    $c = PageRect '.card:has(#starRepo)'
    $wide = Js "($gapJs)('#starRepo')"; $plain = Js "($gapJs)('#openManual')"
    Check "$tag, the mark after 吗？ is as near the text as after a plain title" ([math]::Abs($wide - $plain) -le 1.5 -and $plain -ge 3) "after 吗？ $wide px, after a plain title $plain px"
    if ($c) { Crop "gap-star-$mode-$Scale" $c.x $c.y $c.w $c.h | Out-Null }
    $c = PageRect '.card:has(#openManual)'
    if ($c) { Crop "gap-manual-$mode-$Scale" $c.x $c.y $c.w $c.h | Out-Null }
  }
}

if ($PfDebugBuild) {
  Case 'info marks in the real window: 简体中文, light'
  TipRound 'zh-CN' 'light'
  Case 'info marks in the real window: 简体中文, dark'
  TipRound 'zh-CN' 'dark'
  Case 'info marks in the real window: Deutsch, light'
  TipRound 'de' 'light'
  Case 'info marks in the real window: Deutsch, dark'
  TipRound 'de' 'dark'
} else {
  Case 'info marks in the real window'
  Check 'a debug build (the page is read over CDP)' $false 'run.sh --bin target/wintest-bin-debug'
}
