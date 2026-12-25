# The row of a packaged program's command in the menu of an icon (found after feedback #275: on
# Windows 11, once Bandizip has run, the icon menu had a row 「Bandizip」 that File Explorer's
# classic menu leaves out). Explorer builds that menu with CMF_ASYNCVERBSTATE. With it Windows asks
# a packaged command for its state without leave to be slow: a command that fails that question
# has no row (Bandizip's does, its row is for the Windows 11 menu only), one that answers
# E_PENDING gets its row at once, greyed, and is asked again with leave once the menu is up.
# Without the flag every command is asked with leave before the menu shows, so the row of the
# first kind was there and a slow command of the second kind held the menu back.
# On the Windows 10 kind (measured on Windows Server 2022, build 20348) File Explorer's own menu shows the
# row of the second kind grey and never asks again: it stays grey there, in PecoFence as in Explorer.
# The test command is pf_shellext_fault.dll's second class as a loose package for pf
# (tools/shellext-fault/package/AppxManifest.xml, command.txt says how it answers); registering
# it needs Windows' developer mode, which run.sh --devmode switches on for the run.
#   E  File Explorer's classic menu (Shift+right-click on a desktop icon) for a command that
#      is there, one that refuses the quick question and one that answers "later": what Windows
#      itself does on this box (the same on every build)
#   P  PecoFence's icon menu, with 菜单样式 紧凑 and Windows 11: the same three; a command that
#      takes 1.5 s for its late answer does not hold the menu (greyed, then enabled); one that
#      says late that it is hidden leaves the open menu, and the buttons at the bottom of a menu
#      in Windows 11's look keep their own commands then; the other rows do not change; then a
#      folder, Shift+right-click, a click on the row, 发送到, and a start whose background menu
#      meets a late command (three checks per style and two more fail on 0.5.5)
#   F  the first right-click on a kind of icon whose menu needs three more programs that do not
#      run (as 照片 and 画图 for a picture): they start while the button is held; once the menu
#      of that kind was built, also in the run before, they start side by side
#   run.sh --extra target/wintest-shellext --devmode scripts/wintest/tests/packaged-command.ps1
if (-not $Part) { $Part = 'EP' }
$Win11 = [Environment]::OSVersion.Version.Build -ge 22000
# What a row whose command answered "later" is in the end: enabled, or gone when the command says that it is hidden.
$Later = if ($Win11) { 'enabled' } else { 'grey' }; $LaterHidden = if ($Win11) { 'none' } else { 'grey' }
trap { PfTrap $_; continue }
. C:\pf\kit\deskicons.ps1

$Pkg = "$PfRun\pkg"
$PkgName = 'PecoFence.TestCommand'
$RowText = 'PF command test'
function RowsOf($h) {
  $rows = @()
  foreach ($r in @(MenuRows $h)) {
    $popup = [bool]($r.state -band 0x10)
    $rows += [pscustomobject]@{ text = $r.text; popup = $popup; sep = (-not $popup -and -not $r.text); grey = (-not $popup -and [bool]($r.state -band 3)); L = $r.L; T = $r.T; R = $r.R; B = $r.B }
  }
  return $rows
}
function RowsText($rows) { return (@($rows | ForEach-Object { if ($_.sep) { '----' } elseif ($_.popup) { "$($_.text) >" } else { $_.text } }) -join ' | ') }
# The test command's row in an open menu as a word: none, grey or enabled.
function CmdRow($h) {
  if ($h -eq [IntPtr]::Zero) { return 'no menu' }
  $r = @(RowsOf $h | Where-Object { $_.text -eq $RowText }) | Select-Object -First 1
  if (-not $r) { return 'none' }
  if ($r.grey) { return 'grey' }
  return 'enabled'
}
# What Windows asked the command since the last call, in order: "quick" (without leave to be
# slow) or "slow", with the answer; "invoke" for a click on its row.
function CmdCalls() {
  $c = @()
  foreach ($l in @(Get-Content "$Pkg\calls.log" -ErrorAction SilentlyContinue)) {
    if ($l -match 'CommandState okToBeSlow=(\w+) answer=(\S+) state=(\d)') { $c += "$(if ($Matches[1] -eq 'true') { 'slow' } else { 'quick' }):$(switch ($Matches[2]) { '0x0' { if ($Matches[3] -eq '2') { 'hidden' } else { 'there' } } '0x80004005' { 'refused' } '0x8000000a' { 'later' } default { $Matches[2] } })" }
    elseif ($l -match 'CommandInvoke') { $c += 'invoke' }
  }
  Remove-Item "$Pkg\calls.log" -ErrorAction SilentlyContinue
  return $c
}
# How the command answers from now on; a late answer to the menu before is in by then.
function SetMode($mode) { Start-Sleep -Milliseconds 2200; Set-Content "$Pkg\command.txt" $mode -Encoding ASCII; $null = CmdCalls }
# Explorer's classic menu of a desktop icon (Shift+right-click).
function ExplorerMenu($file) {
  CloseMenus
  $o = [DeskIcons]::Origin() -split ','
  foreach ($line in @([DeskIcons]::List())) {
    $p = $line -split '\|'
    if ((Split-Path -Leaf $p[0].Trim()) -ne $file) { continue }
    [G]::KeyDown(0x10); [G]::RClick([int]$o[0] + [int]$p[1].Trim() + 36, [int]$o[1] + [int]$p[2].Trim() + 30); $h = MenuWin 8; [G]::KeyUp(0x10)
    return $h
  }
  return [IntPtr]::Zero
}
# Explorer's menu for a mode: the row 1.2 s after the menu came up and what Windows asked. In
# the first seconds after a package is registered an Explorer menu now and then has no row and
# asks nothing: such a menu is opened again.
function ExplorerRound($mode) {
  SetMode $mode
  for ($try = 1; $try -le 4; $try++) {
    $h = ExplorerMenu 'pc a.txt'; Start-Sleep -Milliseconds 1200
    $row = CmdRow $h; $calls = @(CmdCalls)
    CloseMenus
    if ($calls.Count) { break }
    Start-Sleep -Seconds 4
  }
  return [pscustomobject]@{ row = $row; calls = ($calls -join ' '); tries = $try }
}
# PecoFence's menu of an icon in the fence PC: stays open in $script:Menu.
function IconMenu($name, [switch]$Shift) {
  CloseMenus
  $p = ItemPt 'PC' $name
  if ($Shift) { [G]::KeyDown(0x10) }
  [G]::RClick($p[0], $p[1]); $script:Menu = MenuWin 8
  if ($Shift) { [G]::KeyUp(0x10) }
  Start-Sleep -Milliseconds 300
}
function QueryMs() { $l = @(PfLogAll | Where-Object { $_ -match 'item menu built' }) | Select-Object -Last 1; if ($l -match 'query_ms=([\d.]+)') { return [double]$Matches[1] }; return -1 }
function MenuShot($name) { if ($script:Menu -eq [IntPtr]::Zero) { return }; $r = Rect $script:Menu; Crop $name ([math]::Max(0, $r.L - 8)) ([math]::Max(0, $r.T - 8)) ($r.R - $r.L + 16) ($r.B - $r.T + 16) | Out-Null }
function PcClean() { Get-ChildItem -LiteralPath $PfDesk -Force -ErrorAction SilentlyContinue | Where-Object { $_.Name -like 'pc *' } | Remove-Item -Recurse -Force -ErrorAction SilentlyContinue }

Case 'setup'
CloseWindows
PcClean
DeskFile 'pc a.txt' | Out-Null
DeskFile 'pc 文本.txt' | Out-Null
New-Item -ItemType Directory -Force (Join-Path $PfDesk 'pc 文件夹') | Out-Null
$have = (Test-Path "$PfExtra\pf_shellext_fault.dll") -and (Test-Path "$PfExtra\AppxManifest.xml")
Check 'the test command and its package manifest are on the box' $have 'run.sh --extra target/wintest-shellext brings them'
New-Item -ItemType Directory -Force $Pkg | Out-Null
Copy-Item "$PfExtra\pf_shellext_fault.dll", "$PfExtra\pf_old_dialog.exe", "$PfExtra\AppxManifest.xml" $Pkg -Force
$logo = New-Object System.Drawing.Bitmap 150, 150; $logo.Save("$Pkg\logo.png", [System.Drawing.Imaging.ImageFormat]::Png); $logo.Dispose()
Set-Content "$Pkg\command.txt" 'always' -Encoding ASCII
Get-AppxPackage -Name $PkgName | Remove-AppxPackage
$regError = ''
try { Add-AppxPackage -Register "$Pkg\AppxManifest.xml" -ErrorAction Stop } catch { $regError = "$_" }
$registered = [bool](Get-AppxPackage -Name $PkgName)
Check 'the test command is registered as a package for pf' $registered "developer mode (run.sh --devmode): $((Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\AppModelUnlock' -ErrorAction SilentlyContinue).AllowDevelopmentWithoutDevLicense); $regError"
# Windows takes a new package's commands in over the next seconds.
Start-Sleep -Seconds 12
if ($Part -match 'E' -and -not $Win11) {
  # On the Windows 10 kind File Explorer has the commands of the packages that were there when it started, and no later
  # ones (Windows Server 2022, right after a sign-in: no row and no question in four menus, both after a restart of it).
  Stop-Process -Name explorer -Force; Start-Sleep -Seconds 12
  if (-not (Get-Process explorer -ErrorAction SilentlyContinue)) { Start-Process explorer; Start-Sleep -Seconds 10 }
}

if ($Part -match 'E' -and $registered) {
  Case 'E File Explorer, the classic menu of a desktop icon'
  $e = ExplorerRound 'always'
  Check 'E a packaged command that is there has its row, asked the quick way' ($e.row -eq 'enabled' -and $e.calls -eq 'quick:there') "row: $($e.row); asked: $($e.calls); menus opened: $($e.tries)"
  $e = ExplorerRound 'refuse-fast'
  Check 'E a packaged command that refuses the quick question has no row' ($e.row -eq 'none' -and $e.calls -eq 'quick:refused') "row: $($e.row); asked: $($e.calls); menus opened: $($e.tries)"
  $e = ExplorerRound 'pending-fast'
  Check 'E a packaged command that answers "later" has its row and is asked again with leave (Windows 10: it stays grey)' ($e.row -eq $Later -and $e.calls -eq $(if ($Win11) { 'quick:later slow:there' } else { 'quick:later' })) "row: $($e.row); asked: $($e.calls); menus opened: $($e.tries)"
}

if ($Part -match 'P' -and $registered) {
  Case 'P a start whose background menu meets a late command'
  SetMode 'pending-slow'
  PfStart
  Pf settings set featureTips false | Out-Null
  ClearFences | Out-Null
  Pf fence create --title PC --rect '300,150,400,220' | Out-Null
  Start-Sleep -Seconds 2
  Pf item move (Join-Path $PfDesk 'pc 文本.txt') (Join-Path $PfDesk 'pc 文件夹') --to PC | Out-Null
  Pf fence set PC sort name | Out-Null
  $warm = PfWaitLog 'shell menu prewarmed|shell menu prewarm failed|shell menu not prewarmed' 60
  Start-Sleep -Seconds 3
  Check 'P the menu built in the background at the start is built, and PecoFence runs' ($warm -match 'shell menu prewarmed' -and (PfAlive)) "$($warm -replace '^\S+\s+', ''); asked: $((CmdCalls) -join ' ')"

  foreach ($style in 'compact', 'windows11') {
    Case "P the icon menu, menu style $style"
    Pf settings set menuStyle $style | Out-Null
    $others = @{}
    SetMode 'always'
    IconMenu 'pc 文本'; Start-Sleep -Milliseconds 900
    $row = CmdRow $script:Menu; $calls = (CmdCalls) -join ' '
    $others['always'] = RowsText @(RowsOf $script:Menu | Where-Object { $_.text -ne $RowText })
    if ($style -eq 'compact') { Log "P rows: $(RowsText (RowsOf $script:Menu))"; MenuShot 'P-there' }
    Check "P $($style): a packaged command that is there has its row" ($row -eq 'enabled') "row: $row; asked: $calls"

    SetMode 'refuse-fast'
    IconMenu 'pc 文本'; Start-Sleep -Milliseconds 900
    $row = CmdRow $script:Menu; $calls = (CmdCalls) -join ' '
    $others['refuse-fast'] = RowsText @(RowsOf $script:Menu | Where-Object { $_.text -ne $RowText })
    if ($style -eq 'compact') { MenuShot 'P-refuses' }
    Check "P $($style): a packaged command that refuses the quick question has no row, as in Explorer" ($row -eq 'none' -and $calls -eq 'quick:refused') "row: $row; asked: $calls"

    SetMode 'pending-fast'
    IconMenu 'pc 文本'; Start-Sleep -Milliseconds 900
    $row = CmdRow $script:Menu; $calls = (CmdCalls) -join ' '
    $others['pending-fast'] = RowsText @(RowsOf $script:Menu | Where-Object { $_.text -ne $RowText })
    Check "P $($style): a packaged command that answers ""later"" has its row" ($row -eq $Later) "row: $row; asked: $calls"
    Check "P $($style): the other rows are the same whatever the command answers" ($others['always'] -and $others['always'] -eq $others['refuse-fast'] -and $others['always'] -eq $others['pending-fast']) "there: $($others['always']) // refuses: $($others['refuse-fast']) // later: $($others['pending-fast'])"

    SetMode 'pending-slow'
    IconMenu 'pc 文本'
    $early = CmdRow $script:Menu; $q = QueryMs
    if ($style -eq 'compact') { MenuShot 'P-late-before-the-answer' }
    Start-Sleep -Milliseconds 2600
    $late = CmdRow $script:Menu; $calls = (CmdCalls) -join ' '
    if ($style -eq 'compact') { MenuShot 'P-late-after-the-answer' }
    Check "P $($style): a command that takes 1.5 s for its late answer does not hold the menu: grey at first, enabled after the answer (Windows 10: it stays grey)" ($q -ge 0 -and $q -lt 1000 -and $early -eq 'grey' -and $late -eq $Later) "Windows' part built in $q ms; row at 0.3 s: $early; at 2.9 s: $late; asked: $calls"

    SetMode 'pending-hidden'
    IconMenu 'pc 文本'
    $early = CmdRow $script:Menu; $q = QueryMs
    Start-Sleep -Milliseconds 2600
    $late = CmdRow $script:Menu; $calls = (CmdCalls) -join ' '
    Check "P $($style): a command that says late that it is hidden leaves the open menu (Windows 10: it stays grey)" ($q -ge 0 -and $q -lt 1000 -and $early -eq 'grey' -and $late -eq $LaterHidden) "Windows' part built in $q ms; row at 0.3 s: $early; at 2.9 s: $late; asked: $calls"
    CloseMenus
  }

  # (A menu has these buttons in Windows 11's look alone, which Windows 10 does not have.)
  if ($Win11) {
  Case 'P the buttons at the bottom of the menu, after a row above them has gone'
  Pf fence move PC --rect '300,560,400,220' | Out-Null
  SetMode 'pending-hidden'
  IconMenu 'pc 文本'; Start-Sleep -Milliseconds 2600
  # The last five items: each has a fifth of the row's height for its place and a fifth of its width on the screen.
  $five = @(MenuRows $script:Menu | Where-Object { $_.text } | Select-Object -Last 5); $w = ($five[0].R - $five[0].L) / 5; $bad = @()
  foreach ($i in 0..4) {
    [G]::MoveTo([int]($five[0].L + $w * ($i + 0.5)) + 5, $five[0].T + 20); Start-Sleep -Milliseconds 250
    $hot = (@(MenuRows $script:Menu | Where-Object { $_.state -band 0x80 }) | ForEach-Object { $_.text }) -join '|'
    if ($hot -ne $five[$i].text) { $bad += "over '$($five[$i].text)' it is '$hot'" }
  }
  Check 'P the button under the pointer is the highlighted one' ((CmdRow $script:Menu) -eq 'none' -and $five[0].text -match '^Cut' -and -not $bad.Count) "$(($five | ForEach-Object { $_.text }) -join ' | '); $($bad -join '; ')"
  $r = Rect $script:Menu; $edge = [Px]::Grab($r.L + 60, $r.T, 1, 1); $grey = $edge.GetPixel(0, 0).R; $edge.Dispose()
  Check 'P the line around the menu keeps its light grey' ($grey -ge 0xDD) "grey $grey"
  [Windows.Forms.Clipboard]::Clear(); [G]::Click([int]($five[0].L + $w * 0.5) + 5, $five[0].T + 20); Start-Sleep -Milliseconds 900
  Check 'P a click on Cut cuts' ((ClipEffect) -eq 2) "effect $(ClipEffect)"
  Pf fence move PC --rect '300,150,400,220' | Out-Null
  }

  Case 'P a folder, Shift, a click'
  Pf settings set menuStyle compact | Out-Null
  SetMode 'always'
  IconMenu 'pc 文件夹'; Start-Sleep -Milliseconds 900
  $there = CmdRow $script:Menu
  SetMode 'refuse-fast'
  IconMenu 'pc 文件夹'; Start-Sleep -Milliseconds 900
  $refused = CmdRow $script:Menu; $calls = (CmdCalls) -join ' '
  Check 'P the menu of a folder: the row of a command that is there, none for one that refuses' ($there -eq 'enabled' -and $refused -eq 'none' -and $calls -eq 'quick:refused') "there: $there; refuses: $refused, asked: $calls"
  IconMenu 'pc 文本' -Shift; Start-Sleep -Milliseconds 900
  $refused = CmdRow $script:Menu; $calls = (CmdCalls) -join ' '
  SetMode 'always'
  IconMenu 'pc 文本' -Shift; Start-Sleep -Milliseconds 900
  $there = CmdRow $script:Menu
  Check 'P Shift+right-click: the row of a command that is there, none for one that refuses' ($there -eq 'enabled' -and $refused -eq 'none' -and $calls -eq 'quick:refused') "there: $there; refuses: $refused, asked: $calls"
  SetMode 'always'
  IconMenu 'pc 文本'; Start-Sleep -Milliseconds 600
  $picked = MenuPick "^$RowText$" $script:Menu
  Start-Sleep -Milliseconds 1500
  $calls = @(CmdCalls)
  Check 'P a click on the row runs the command once' ($picked -and @($calls | Where-Object { $_ -eq 'invoke' }).Count -eq 1) "clicked: '$picked'; the command got: $($calls -join ' ')"
  IconMenu 'pc 文本'; Start-Sleep -Milliseconds 600
  $send = @(RowsOf $script:Menu | Where-Object { $_.popup -and $_.text -match '^(Send to|发送到)' }) | Select-Object -First 1
  $sub = @()
  if ($send) {
    [G]::Click([int](($send.L + $send.R) / 2), [int](($send.T + $send.B) / 2))
    for ($i = 0; $i -lt 30 -and -not $sub.Count; $i++) { Start-Sleep -Milliseconds 100; $w = @([W]::Tops('#32768') | Where-Object { $_ -ne $script:Menu }) | Select-Object -First 1; if ($w) { Start-Sleep -Milliseconds 500; $sub = @(RowsOf $w) } }
  }
  Check 'P 发送到 opens with the places Windows lists there' ($send -and @($sub | Where-Object { $_.text }).Count -ge 2) "entries: $(RowsText $sub)"
  CloseMenus
  PfQuit

  # Windows runs the command in a process of its own, which ends 5 s after the last menu object that used it. With the menu
  # built at the start let go at once (until 0.5.6), the first right-click started it again: 1.1 s with ten such programs.
  Case 'P the command''s process waits for the first right-click after a start'
  function CmdProcs() { return @(Get-CimInstance Win32_Process -Filter "Name='dllhost.exe'" | Where-Object { $_.CommandLine -match '7C0F1E5B-51B6-4E0C' } | ForEach-Object { $_.ProcessId }) }
  function CmdProcsGone($sec) { for ($i = 0; $i -lt $sec * 2 -and @(CmdProcs).Count; $i++) { Start-Sleep -Milliseconds 500 }; return (@(CmdProcs).Count -eq 0) }
  $before = CmdProcsGone 20
  PfStart
  $warm = PfWaitLog 'shell menu prewarmed|shell menu prewarm failed|shell menu not prewarmed' 60
  Start-Sleep -Seconds 12
  $kept = @(CmdProcs)
  IconMenu 'pc 文本'; Start-Sleep -Milliseconds 600
  $row = CmdRow $script:Menu; $used = @(CmdProcs)
  CloseMenus
  Check 'P 12 s after the menu of the start its process is there, and the first right-click uses it' ($before -and $kept.Count -eq 1 -and "$used" -eq "$kept" -and $row -eq 'enabled') "gone before the start: $before; kept: $kept; at the right-click: $used; row: $row; $($warm -replace '^\S+\s+', '')"
  PfQuit
  PfStart
  $null = PfWaitLog 'shell menu prewarmed|shell menu prewarm failed|shell menu not prewarmed' 60
  Start-Sleep -Seconds 2
  $kept = @(CmdProcs)
  PfQuit
  Check 'P PecoFence ends before any right-click: the process ends too' ($kept.Count -eq 1 -and (CmdProcsGone 15)) "kept: $kept; left: $(@(CmdProcs))"
}

if ($Part -match 'F' -and $registered) {
  Case 'F three more programs with an entry for folders alone'
  $More = 'A1', 'A2', 'A3'
  foreach ($m in $More) {
    $dir = "$PfRun\pkg$m"; New-Item -ItemType Directory -Force $dir | Out-Null
    Copy-Item "$Pkg\*" $dir -Recurse -Force -Exclude 'calls.log', 'AppxManifest.xml', 'microsoft.system.package.metadata'
    $text = [IO.File]::ReadAllText("$Pkg\AppxManifest.xml") -replace 'Name="PecoFence.TestCommand"', "Name=""PecoFence.TestCommand$m""" -replace '7C0F1E5B-', "7C0F1E$m-"
    $text = $text -replace '(?s)<desktop5:ItemType Type="\*">.*?</desktop5:ItemType>', ''
    [IO.File]::WriteAllText("$dir\AppxManifest.xml", $text)
    try { Add-AppxPackage -Register "$dir\AppxManifest.xml" -ErrorAction Stop } catch { Log "register $m : $_" }
  }
  Check 'F they are registered' (@($More | Where-Object { Get-AppxPackage -Name "PecoFence.TestCommand$_" }).Count -eq 3)
  Start-Sleep -Seconds 12
  # Their processes, with the time each was started, the first one first.
  function MoreProcs() { return @(Get-CimInstance Win32_Process -Filter "Name='dllhost.exe'" | Where-Object { $_.CommandLine -match '7C0F1EA[123]-51B6-4E0C' } | Sort-Object CreationDate) }
  function Spread($procs) { if ($procs.Count -lt 3) { return 99999 }; return [int]($procs[-1].CreationDate - $procs[0].CreationDate).TotalMilliseconds }
  # The menu of the text file is asked for: the one of the folder is let go, and its programs end.
  function Cold() { IconMenu 'pc 文本'; CloseMenus; for ($i = 0; $i -lt 40 -and @(MoreProcs).Count; $i++) { Start-Sleep -Milliseconds 500 }; return (@(MoreProcs).Count -eq 0) }
  # The right button goes down on the folder and up after $hold ms.
  function PressFolder($hold) {
    CloseMenus; $p = ItemPt 'PC' 'pc 文件夹'; [G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 300
    [G]::mouse_event(8, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds $hold
    $script:Held = @(MoreProcs); $script:Before = @([W]::Tops('#32768')).Count
    [G]::mouse_event(16, 0, 0, 0, [UIntPtr]::Zero); $script:Menu = MenuWin 8; Start-Sleep -Milliseconds 500
  }
  function OnScreenMs() { $l = @(PfLogAll | Where-Object { $_ -match 'item menu on screen' }) | Select-Object -Last 1; if ($l -match ' ms=([\d.]+)') { return [double]$Matches[1] }; return -1 }
  function CmdRows() { return @(RowsOf $script:Menu | Where-Object { $_.text -eq $RowText -and -not $_.grey }).Count }
  Remove-Item "$env:LOCALAPPDATA\PecoFence\menu-programs.txt" -ErrorAction SilentlyContinue
  function StartF() {
    PfStart; $null = PfWaitLog 'shell menu prewarmed|shell menu prewarm failed|shell menu not prewarmed' 60; Start-Sleep -Seconds 2
  }
  StartF
  Pf settings set featureTips false | Out-Null; Pf settings set menuStyle compact | Out-Null
  ClearFences | Out-Null
  Pf fence create --title PC --rect '300,150,400,220' | Out-Null
  Start-Sleep -Seconds 2
  Pf item move (Join-Path $PfDesk 'pc 文本.txt') (Join-Path $PfDesk 'pc 文件夹') --to PC | Out-Null
  Pf fence set PC sort name | Out-Null; Start-Sleep -Seconds 1

  Case 'F the button is held on the folder'
  # The first start of the three ever: 0.6 s and more, their files were never read.
  $cold = Cold
  PressFolder 2000
  $first = Spread $Held; $ms = OnScreenMs; $rows = CmdRows
  Check 'F while the button is down the programs of its menu start, and no menu shows' ($cold -and $Held.Count -eq 3 -and $Before -eq 0) "none ran before: $cold; run while it is held: $($Held.Count); menus before the release: $Before"
  Check 'F the release shows the menu that was built meanwhile, with their rows' ($rows -eq 4 -and $ms -ge 0 -and $ms -lt 60) "rows: $rows; $ms ms after the release"
  MenuShot 'F-held'; CloseMenus

  Case 'F the next one of that kind, and after a restart'
  foreach ($when in 'the same run', 'after a restart') {
    if ($when -match 'restart') { PfQuit; StartF }
    $cold = Cold
    PressFolder 1000
    $next = Spread $Held; $rows = CmdRows
    # One after the other, 139 and 145 ms lay between the first start and the last (the very first time, with files that were never read, 0.6 s); side by side 0 and 8 ms.
    Check "F $($when): the programs start side by side" ($cold -and $rows -eq 4 -and $next -lt 60) "none ran before: $cold; from the first to the last start $next ms, the first time $first ms; rows: $rows"
    CloseMenus
  }

  Case 'F the button comes up somewhere else'
  $p = ItemPt 'PC' 'pc 文件夹'; [G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 200
  [G]::mouse_event(8, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 60; [G]::MoveTo($p[0] + 90, $p[1] + 70); [G]::mouse_event(16, 0, 0, 0, [UIntPtr]::Zero)
  Start-Sleep -Milliseconds 1200; $none = @([W]::Tops('#32768')).Count -eq 0
  IconMenu 'pc 文本'; $text = CmdRows; CloseMenus
  PressFolder 40; $folder = CmdRows; CloseMenus
  Check 'F no menu then, and the next menus are those of their icons' ($none -and $text -eq 1 -and $folder -eq 4 -and (PfAlive)) "no menu: $none; rows of the text file: $text; of the folder: $folder"

  function LogCount($what) { return @(PfLogAll | Where-Object { $_ -match $what }).Count }
  Case 'F the icon is dragged with the right button, Esc ends the drag'
  $dropped = LogCount 'went down is not shown'; $helpers = LogCount 'shell helper: starting one '
  $p = ItemPt 'PC' 'pc 文件夹'; [G]::MoveTo($p[0], $p[1]); Start-Sleep -Milliseconds 200
  [G]::mouse_event(8, 0, 0, 0, [UIntPtr]::Zero); foreach ($i in 1..12) { Start-Sleep -Milliseconds 30; [G]::MoveTo($p[0] + 6 * $i, $p[1] + 5 * $i) }
  [G]::Press(0x1B); Start-Sleep -Milliseconds 300; [G]::mouse_event(16, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 700
  $menus = @([W]::Tops('#32768')).Count; Start-Sleep -Milliseconds 4300
  $dropped = (LogCount 'went down is not shown') - $dropped
  IconMenu 'pc 文本'; $text = CmdRows; CloseMenus; $helpers = (LogCount 'shell helper: starting one ') - $helpers
  Check 'F no menu; what was built for the drag is dropped by itself, and the same helper builds the next menu' ($menus -eq 0 -and $dropped -ge 1 -and $text -eq 1 -and $helpers -eq 0) "menus: $menus; lines about it in the two logs: $dropped; rows of the text file: $text; new helpers: $helpers"

  Case 'F the right button on an empty place of the fence'
  $asked = LogCount 'shell helper: a menu is asked for'
  [G]::MoveTo(640, 330); Start-Sleep -Milliseconds 200
  [G]::mouse_event(8, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 700; [G]::mouse_event(16, 0, 0, 0, [UIntPtr]::Zero)
  $script:Menu = MenuWin 8; Start-Sleep -Milliseconds 400; $rows = @(RowsOf $script:Menu).Count; $own = CmdRows; CloseMenus
  $asked = (LogCount 'shell helper: a menu is asked for') - $asked
  Check 'F the fence menu, and no icon menu is asked for' ($rows -gt 3 -and $own -eq 0 -and $asked -eq 0) "rows: $rows, of the test command: $own; asked for: $asked"

  Case 'F the Menu key'
  $cold = Cold
  $p = ItemPt 'PC' 'pc 文件夹'; [G]::Click($p[0], $p[1]); Start-Sleep -Milliseconds 700
  [G]::Press(0x5D); $script:Menu = MenuWin 8; Start-Sleep -Milliseconds 500
  $rows = CmdRows; $next = Spread @(MoreProcs); CloseMenus
  Check 'F the menu of the folder, its programs started side by side' ($cold -and $rows -eq 4 -and $next -lt 60) "none ran before: $cold; from the first to the last start $next ms; rows: $rows"

  Case 'F one of the programs is uninstalled'
  function Started() { return [int]((@(PfLogAll | Where-Object { $_ -match 'build: answered' }) | Select-Object -Last 1) -replace '^.* programs=(\d+).*$', '$1') }
  $null = Cold; PressFolder 1000; $all = Started; CloseMenus
  Get-AppxPackage -Name 'PecoFence.TestCommandA3' | Remove-AppxPackage; Start-Sleep -Seconds 3
  $cold = Cold
  PressFolder 1000; $rows = CmdRows; CloseMenus
  $started = Started
  Check 'F it is not started, the others are' ($cold -and $rows -eq 3 -and $all -ge 3 -and $started -eq $all - 1 -and (PfAlive)) "none ran before: $cold; rows: $rows; started: $started, before it was uninstalled $all"
  PfQuit
  foreach ($m in $More) { Get-AppxPackage -Name "PecoFence.TestCommand$m" | Remove-AppxPackage }
  Check 'F they are gone' (-not @($More | Where-Object { Get-AppxPackage -Name "PecoFence.TestCommand$_" }).Count)
}

Case 'cleanup'
Start-Sleep -Seconds 2
Get-AppxPackage -Name $PkgName | Remove-AppxPackage
PcClean
Check 'the test package and the test files are gone' (-not (Get-AppxPackage -Name $PkgName) -and @(Get-ChildItem -LiteralPath $PfDesk -Force | Where-Object { $_.Name -like 'pc *' }).Count -eq 0) "package: $([bool](Get-AppxPackage -Name $PkgName))"
