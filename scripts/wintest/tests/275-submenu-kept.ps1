# A submenu of another program's menu extension in the icon menu (feedback #275: with Bandizip's
# cascaded menu on, its entry was missing from the menu of a folder and of several files). The
# menu's own tidying of separators took any entry that opens a submenu of 8 to 15 entries for a
# separator (the number of a submenu's entries is in the high byte of GetMenuState, where the
# separator flag is) and removed it when a real separator stood right after it; a real
# separator right before such an entry went instead. PecoFence's own 「移动到栅栏」 has one entry
# per fence and went the same way with 8 to 15 fences.
#   P  the kit's test extension (tools/shellext-fault, popup.txt) adds a submenu of 3, 9, 15
#      and 16 entries with a separator after it to the menu of a file and of a folder, with
#      菜单样式 Windows 11 and 紧凑: the entry is there with its submenu, one separator after
#      it; an entry of the submenu chosen with the mouse reaches the extension; Windows' own
#      「发送到」 still opens with its entries (9 and 15 fail on 0.5.4)
#   M  with nine fences, a folder in 「桌面」 has 「移动到栅栏」, and a shortcut in another fence
#      has the separator above it (both fail on 0.5.4)
#   R  (--var Part=R, a box with Bandizip and 7-Zip installed; manual) Bandizip's cascaded
#      menu with a dozen entries is in the menu of a folder and of two files, and its
#      entry for a .zip makes the archive; 7-Zip's does too
#   run.sh --extra target/wintest-shellext scripts/wintest/tests/275-submenu-kept.ps1
if (-not $Part) { $Part = 'PM' }
trap { PfTrap $_; continue }

$ExtDir = "$PfRun\ext"
$ExtClsid = '{7C0F1E5A-51B6-4E0C-9C55-70F5C0F3A167}'
$ExtParents = @('HKCU\Software\Classes\*', 'HKCU\Software\Classes\Directory')
$ExtKeys = @('HKCU\Software\Classes\*\shellex\ContextMenuHandlers\PfFaultTest', 'HKCU\Software\Classes\Directory\shellex\ContextMenuHandlers\PfFaultTest')
function RegHas($key) { & reg.exe query $key 2>$null | Out-Null; return ($LASTEXITCODE -eq 0) }
# The test extension as a menu handler for files and folders, for pf only.
function ExtRegister() {
  New-Item -ItemType Directory -Force $ExtDir | Out-Null
  Copy-Item "$PfExtra\pf_shellext_fault.dll" $ExtDir -Force
  $script:ExtHad = @{}
  foreach ($k in $ExtParents) { $script:ExtHad[$k] = (RegHas $k) }
  & reg.exe add "HKCU\Software\Classes\CLSID\$ExtClsid\InprocServer32" /ve /d "$ExtDir\pf_shellext_fault.dll" /f | Out-Null
  & reg.exe add "HKCU\Software\Classes\CLSID\$ExtClsid\InprocServer32" /v ThreadingModel /d Apartment /f | Out-Null
  foreach ($k in $ExtKeys) { & reg.exe add $k /ve /d $ExtClsid /f | Out-Null }
}
function ExtUnregister() {
  foreach ($k in $ExtKeys) { & reg.exe delete $k /f 2>$null | Out-Null }
  & reg.exe delete "HKCU\Software\Classes\CLSID\$ExtClsid" /f 2>$null | Out-Null
  foreach ($k in $ExtParents) { if ($script:ExtHad -and -not $script:ExtHad[$k]) { & reg.exe delete $k /f 2>$null | Out-Null } }
  return @(@($ExtKeys) + @("HKCU\Software\Classes\CLSID\$ExtClsid") | Where-Object { RegHas $_ }).Count
}
# The rows of an open menu: text, whether it opens a submenu and of how many entries, separator.
function Rows($h) {
  $rows = @()
  foreach ($r in @(MenuRows $h)) {
    $popup = [bool]($r.state -band 0x10)
    $rows += [pscustomobject]@{ i = $r.i; text = $r.text; popup = $popup; entries = $(if ($popup) { [int]($r.state -shr 8) } else { 0 }); sep = (-not $popup -and -not $r.text); L = $r.L; T = $r.T; R = $r.R; B = $r.B }
  }
  return $rows
}
function RowsText($rows) { return (@($rows | ForEach-Object { if ($_.sep) { '----' } elseif ($_.popup) { "$($_.text) <$($_.entries)>" } else { $_.text } }) -join ' | ') }
# Right-click on an icon; the menu's rows (nothing when no menu came).
function IconMenu($fence, $name) {
  CloseMenus
  $script:Menu = RClickItem $fence $name
  Start-Sleep -Milliseconds 700
  if ($script:Menu -eq [IntPtr]::Zero) { return @() }
  return @(Rows $script:Menu)
}
# The submenu a row of the open menu opens: clicks the row; its rows.
function OpenSub($row, $rows = @()) {
  $m = Rect $script:Menu
  if (@($rows).Count -gt 0 -and ($row.T -lt $m.T -or $row.B -gt $m.B)) {
    # The row is outside the menu's window: a menu taller than the screen scrolls (a folder's
    # menu on a box with twelve programs' entries has some sixty rows), and a click at the
    # row's place goes beside the menu and closes it. The keyboard goes to the row: Down until
    # the highlight is on it (the menu scrolls along), then Right.
    $downs = 0; $lit = $null
    for ($k = 0; $k -le @($rows).Count + 1 -and -not ($lit -and $lit.i -eq $row.i); $k++) {
      [G]::Press(0x28); Start-Sleep -Milliseconds 40; $downs++
      $lit = @(MenuRows $script:Menu | Where-Object { $_.state -band 0x80 }) | Select-Object -First 1
    }
    Log "the row '$($row.text)' is outside the menu's window (row $($row.T) to $($row.B), window $($m.T) to $($m.B)): reached with the keyboard, Down $downs times, the highlight on '$($lit.text)'"
    [G]::Press(0x27)
  } else {
    [G]::Click([int](($row.L + $row.R) / 2), [int](($row.T + $row.B) / 2))
  }
  for ($i = 0; $i -lt 30; $i++) {
    $sub = @([W]::Tops('#32768') | Where-Object { $_ -ne $script:Menu }) | Select-Object -First 1
    if ($sub) { Start-Sleep -Milliseconds 500; return @(Rows $sub) }
    Start-Sleep -Milliseconds 100
  }
  return @()
}
function ClickRow($row) { [G]::Click([int](($row.L + $row.R) / 2), [int](($row.T + $row.B) / 2)) }
# A picture of the open menu and, when one is open, its submenu.
function MenuShot($name) {
  if ($script:Menu -eq [IntPtr]::Zero) { return }
  $r = Rect $script:Menu; $L = $r.L; $T = $r.T; $Rr = $r.R; $B = $r.B
  $sub = @([W]::Tops('#32768') | Where-Object { $_ -ne $script:Menu }) | Select-Object -First 1
  if ($sub) { $s = Rect $sub; $L = [math]::Min($L, $s.L); $T = [math]::Min($T, $s.T); $Rr = [math]::Max($Rr, $s.R); $B = [math]::Max($B, $s.B) }
  Crop $name ([math]::Max(0, $L - 12)) ([math]::Max(0, $T - 12)) ($Rr - $L + 24) ($B - $T + 24) | Out-Null
}
function SkClean() { Get-ChildItem -LiteralPath $PfDesk -Force -ErrorAction SilentlyContinue | Where-Object { $_.Name -like 'sk *' } | Remove-Item -Recurse -Force -ErrorAction SilentlyContinue }
function SkStart() {
  PfStart
  Pf settings set featureTips false | Out-Null
  ClearFences | Out-Null
  Pf fence create --title SK --rect '300,150,400,220' | Out-Null
  Start-Sleep -Seconds 2
  $null = PfWaitLog 'shell menu prewarmed|shell menu prewarm failed|shell menu not prewarmed' 60
}

Case 'setup'
CloseWindows
SkClean
DeskFile 'sk 文本.txt' | Out-Null
DeskFile 'sk 另一个.txt' | Out-Null
New-Item -ItemType Directory -Force (Join-Path $PfDesk 'sk 文件夹') | Out-Null
Set-Content -LiteralPath (Join-Path $PfDesk 'sk 文件夹\里面.txt') 'x' -Encoding UTF8

if ($Part -match 'P') {
  $dll = Test-Path "$PfExtra\pf_shellext_fault.dll"
  Check 'the test extension is on the box' $dll 'run.sh --extra target/wintest-shellext brings it'
  if ($dll) { ExtRegister }
  SkStart
  Pf item move (Join-Path $PfDesk 'sk 文本.txt') (Join-Path $PfDesk 'sk 文件夹') --to SK | Out-Null
  Pf fence set SK sort name | Out-Null
  Start-Sleep -Seconds 1
  foreach ($style in 'windows11', 'compact') {
    Case "P a submenu of another program, menu style $style"
    Pf settings set menuStyle $style | Out-Null
    foreach ($n in 3, 9, 15, 16) {
      Set-Content "$ExtDir\popup.txt" "$n" -Encoding ASCII
      $seen = @()
      $ok = $true
      foreach ($icon in 'sk 文本', 'sk 文件夹') {
        $rows = @(IconMenu 'SK' $icon)
        $at = -1; for ($i = 0; $i -lt $rows.Count; $i++) { if ($rows[$i].text -eq 'PF popup test') { $at = $i } }
        $row = if ($at -ge 0) { $rows[$at] } else { $null }
        # One separator after it, as the extension put it there, and an entry after that.
        $after = ($at -ge 0 -and $at + 2 -lt $rows.Count -and $rows[$at + 1].sep -and -not $rows[$at + 2].sep)
        $good = ($row -and $row.popup -and $row.entries -eq $n -and $after)
        if (-not $good) { $ok = $false }
        $seen += "$($icon): $(if ($row) { "there, $($row.entries) entries, separator after it: $after" } else { 'MISSING' })"
        if ($n -eq 9 -and $style -eq 'windows11' -and $icon -eq 'sk 文件夹') { Log "P rows: $(RowsText $rows)"; if ($row) { $null = OpenSub $row }; MenuShot 'P-folder-submenu-of-9' }
        CloseMenus
      }
      Check "P $($style): a submenu of $n entries with a separator after it is in the menu of a file and of a folder" $ok ($seen -join '; ')
    }
  }

  Case 'P an entry of the submenu runs'
  Pf settings set menuStyle windows11 | Out-Null
  Set-Content "$ExtDir\popup.txt" '9' -Encoding ASCII
  Remove-Item "$ExtDir\calls.log" -ErrorAction SilentlyContinue
  $rows = @(IconMenu 'SK' 'sk 文本')
  $row = @($rows | Where-Object { $_.text -eq 'PF popup test' }) | Select-Object -First 1
  $picked = ''; $subText = ''
  if ($row) {
    $sub = @(OpenSub $row)
    $entry = @($sub | Where-Object { $_.text -eq 'PF popup entry 3' }) | Select-Object -First 1
    if ($entry) { ClickRow $entry; $picked = $entry.text; Start-Sleep -Milliseconds 1200 }
    $subText = RowsText $sub
  }
  CloseMenus
  $calls = @(Get-Content "$ExtDir\calls.log" -ErrorAction SilentlyContinue | Where-Object { $_ -match 'host=pecofence(-shell)?\.exe' -and $_ -match 'InvokeCommand command' })
  Check 'P the third entry of the submenu, clicked, reaches the extension as its third command' ($picked -and $calls.Count -eq 1 -and $calls[0] -match 'InvokeCommand command 2$') "clicked: '$picked'; submenu: $subText; calls: $(($calls -join ' / ') -replace 'ms=\d+ ', '')"

  Case 'P Send to still opens'
  $rows = @(IconMenu 'SK' 'sk 文本')
  $send = @($rows | Where-Object { $_.popup -and $_.text -match '^(Send to|发送到)' }) | Select-Object -First 1
  $sub = if ($send) { @(OpenSub $send) } else { @() }
  Check 'P 发送到 opens with the places Windows lists there' ($send -and @($sub | Where-Object { $_.text }).Count -ge 2) "entries: $(RowsText $sub)"
  CloseMenus
  PfQuit
  if ($dll) { $left = ExtUnregister; Check 'P the test extension is unregistered again' ($left -eq 0) "keys left: $left" }
}

if ($Part -match 'M') {
  Case 'M Move to fence with nine fences'
  SkStart
  foreach ($k in 1..8) { Pf fence create --title "SK$k" --rect "$(100 + ($k % 4) * 330),$(420 + [math]::Floor(($k - 1) / 4) * 170),300,150" | Out-Null }
  Start-Sleep -Seconds 2
  $s = (New-Object -ComObject WScript.Shell).CreateShortcut((Join-Path $PfDesk 'sk notepad.lnk')); $s.TargetPath = "$env:WINDIR\notepad.exe"; $s.Save()
  Start-Sleep -Seconds 3
  Pf item move (Join-Path $PfDesk 'sk notepad.lnk') --to SK | Out-Null
  Start-Sleep -Seconds 1
  $inbox = @(PfJson fence list) | Where-Object { $_ -and $_.kind -eq 'inbox' } | Select-Object -First 1
  $rows = @(IconMenu $inbox.title 'sk 文件夹')
  $move = @($rows | Where-Object { $_.popup -and $_.text -match '^(Move to fence|移动到栅栏)' }) | Select-Object -First 1
  Log "M folder in $($inbox.title): $(RowsText $rows)"
  if ($move) { $null = OpenSub $move }
  MenuShot 'M-folder-in-desktop-fence'
  Check 'M a folder in the Desktop fence has 移动到栅栏 with its nine or more fences' ($move -and $move.entries -ge 8 -and $move.entries -le 15) "$(if ($move) { "there, $($move.entries) fences" } else { 'MISSING' }); $(RowsText $rows)"
  CloseMenus
  $rows = @(IconMenu 'SK' 'sk notepad')
  $at = -1; for ($i = 0; $i -lt $rows.Count; $i++) { if ($rows[$i].popup -and $rows[$i].text -match '^(Move to fence|移动到栅栏)') { $at = $i } }
  Check 'M a shortcut in a fence has the separator above 移动到栅栏' ($at -ge 1 -and $rows[$at - 1].sep) "$(RowsText $rows)"
  CloseMenus
  PfQuit
}

if ($Part -match 'R') {
  Case 'R Bandizip and 7-Zip, cascaded'
  $bz = RegHas 'HKLM\SOFTWARE\Classes\Directory\shellex\ContextMenuHandlers\AABdzCtx'
  $zip7 = RegHas 'HKLM\SOFTWARE\Classes\Directory\shellex\ContextMenuHandlers\7-Zip'
  Check 'R Bandizip and 7-Zip are installed on this box' ($bz -and $zip7) "Bandizip: $bz; 7-Zip: $zip7"
  # Bandizip's cascaded menu with a dozen entries (feedback #275 had it so): its options are
  # pf's, and its extension reads them when it is loaded. As installed its three entries stand
  # in the menu itself. Switched on here, put back at the end.
  $bzKey = 'HKCU:\Software\Bandizip'
  $bzOn = @('shell_ShowSubmenu', 'shell_ArchivingAndDel', 'shell_ArchivingAndEmail', 'shell_AddtoZip', 'shell_ArchivingZipx', 'shell_ArchivingExe', 'shell_ArchivingTar', 'shell_ArchivingTgz', 'shell_ArchivingLzh', 'shell_ArchivingIso')
  $bzWas = @{}
  foreach ($n in $bzOn) { $bzWas[$n] = (Get-ItemProperty $bzKey -ErrorAction SilentlyContinue).$n }
  Log "R Bandizip's options as they were: $((@($bzOn | ForEach-Object { "$_=$($bzWas[$_])" })) -join ' ')"
  if (Test-Path $bzKey) { foreach ($n in $bzOn) { Set-ItemProperty $bzKey $n 1 -Type DWord } }
  SkStart
  Pf item move (Join-Path $PfDesk 'sk 文本.txt') (Join-Path $PfDesk 'sk 另一个.txt') (Join-Path $PfDesk 'sk 文件夹') --to SK | Out-Null
  Pf fence set SK sort name | Out-Null
  Start-Sleep -Seconds 1
  # a folder (once Bandizip has run it also has a packaged entry with a single row, as in
  # Explorer's menu: the cascaded one is the one with the most rows)
  $rows = @(IconMenu 'SK' 'sk 文件夹')
  Log "R folder: $(RowsText $rows)"
  $b = @($rows | Where-Object { $_.popup -and $_.text -match 'Bandizip' } | Sort-Object entries -Descending) | Select-Object -First 1
  $sub = if ($b) { @(OpenSub $b) } else { @() }
  Log "R Bandizip's submenu: $(RowsText $sub)"
  MenuShot 'R-folder-bandizip'
  Check 'R the menu of a folder has Bandizip with its submenu' ($b -and @($sub).Count -eq $b.entries -and $b.entries -ge 8) "$(if ($b) { "there, $($b.entries) entries" } else { 'MISSING' }); $(RowsText $rows)"
  $zipRow = @($sub | Where-Object { $_.text -match '\.zip' }) | Select-Object -First 1
  if ($zipRow) { ClickRow $zipRow }
  $made = $false
  for ($i = 0; $i -lt 60 -and -not $made; $i++) { Start-Sleep -Milliseconds 500; $made = [bool]@(Get-ChildItem -LiteralPath $PfDesk -Filter 'sk 文件夹*.zip' -ErrorAction SilentlyContinue).Count }
  Check "R Bandizip's entry for a .zip, chosen from the submenu, makes the archive" $made "clicked: '$($zipRow.text)'; on the desktop: $(@(Get-ChildItem -LiteralPath $PfDesk -Filter 'sk *' | ForEach-Object { $_.Name }) -join ', ')"
  CloseMenus; Start-Sleep -Seconds 2
  Get-Process Bandizip -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
  # two files
  $pa = ItemPt 'SK' 'sk 另一个'; $pb = ItemPt 'SK' 'sk 文本'
  [G]::Click($pa[0], $pa[1]); Start-Sleep -Milliseconds 400
  [G]::KeyDown(0x11); [G]::Click($pb[0], $pb[1]); [G]::KeyUp(0x11); Start-Sleep -Milliseconds 400
  [G]::RClick($pb[0], $pb[1]); $script:Menu = MenuWin 8; Start-Sleep -Milliseconds 700
  $rows = @(Rows $script:Menu)
  Log "R two files: $(RowsText $rows)"
  $b = @($rows | Where-Object { $_.popup -and $_.text -match 'Bandizip' } | Sort-Object entries -Descending) | Select-Object -First 1
  if ($b) { $null = OpenSub $b }
  MenuShot 'R-two-files-bandizip'
  Check 'R the menu of two files has Bandizip with its submenu' ($b -and $b.entries -ge 8) "$(if ($b) { "there, $($b.entries) entries" } else { 'MISSING' }); $(RowsText $rows)"
  CloseMenus
  # 7-Zip's cascaded menu on the folder
  $rows = @(IconMenu 'SK' 'sk 文件夹')
  $z = @($rows | Where-Object { $_.popup -and $_.text -match '^7-Zip' }) | Select-Object -First 1
  $sub = if ($z) { @(OpenSub $z) } else { @() }
  $zRow = @($sub | Where-Object { $_.text -match '\.7z"?$' }) | Select-Object -First 1
  if ($zRow) { ClickRow $zRow }
  $made7 = $false
  for ($i = 0; $i -lt 40 -and -not $made7; $i++) { Start-Sleep -Milliseconds 500; $made7 = [bool]@(Get-ChildItem -LiteralPath $PfDesk -Filter 'sk 文件夹*.7z' -ErrorAction SilentlyContinue).Count }
  Check "R 7-Zip's submenu is there and its entry for a .7z makes the archive" ($z -and $made7) "7-Zip: $(if ($z) { "$($z.entries) entries" } else { 'MISSING' }); clicked: '$($zRow.text)'; archive made: $made7"
  CloseMenus
  # the other submenus open with their entries
  foreach ($name in 'TortoiseGit', 'WinRAR', 'Send to|发送到', 'Include in library|包含到库中') {
    $rows = @(IconMenu 'SK' 'sk 文件夹')
    $p = @($rows | Where-Object { $_.popup -and ($_.text -replace '&', '') -match "^($name)" }) | Select-Object -First 1
    if (-not $p) { Log "R ($name): no such entry in the folder's menu on this box"; CloseMenus; continue }
    $sub = @(OpenSub $p $rows)
    Check "R the submenu of $name opens with its entries" (@($sub | Where-Object { $_.text }).Count -ge 1) "$(RowsText $sub)"
    CloseMenus
  }
  PfQuit
  if (Test-Path $bzKey) { foreach ($n in $bzOn) { if ($null -ne $bzWas[$n]) { Set-ItemProperty $bzKey $n ([int]$bzWas[$n]) -Type DWord } else { Remove-ItemProperty $bzKey $n -ErrorAction SilentlyContinue } } }
}

Case 'cleanup'
Start-Sleep -Seconds 1
SkClean
Check 'the test files are gone' (@(Get-ChildItem -LiteralPath $PfDesk -Force | Where-Object { $_.Name -like 'sk *' }).Count -eq 0) ''
