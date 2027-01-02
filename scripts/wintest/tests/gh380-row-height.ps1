# GitHub #380: the icon spacing of a fence sets the height of its rows in the list and details views: 22, 28 and 36
# DIPs at compact, normal and loose (on 0.5.7 a row is 28 whatever the spacing). For each: the height that shows every
# row, and a click in the middle of the last row takes the last file.
#   run.sh scripts/wintest/tests/gh380-row-height.ps1
trap { PfTrap $_; continue }
$names = @(1..12 | ForEach-Object { 'gh380 {0:00}.txt' -f $_ })

Case 'setup'
CloseWindows
foreach ($n in $names) { DeskFile $n | Out-Null }
PfStart
Pf settings set featureTips false | Out-Null
Pf settings set snapping.sizeToCells false | Out-Null
ClearFences | Out-Null
$f = PfJson fence create --title 'GH380' --rect '60,60,420,560'; $id = $(if ($f.fence) { $f.fence.id } else { $f.id })
Pf item move --glob 'gh380*' --to $id | Out-Null
Pf fence set $id sort name | Out-Null

foreach ($view in 'list', 'details') {
  Case "the $view view"
  Pf fence set $id layout $view | Out-Null
  foreach ($s in @('compact', 22), @('normal', 28), @('loose', 36)) {
    Pf fence set $id spacing $s[0] | Out-Null; Pf fence resize $id --h 560 | Out-Null; Start-Sleep -Milliseconds 900
    $g = FenceGet $id; $head = $(if ($view -eq 'details') { 28 } else { 0 })
    # The title row, the details header, 4 over and under the rows and 2 to spare.
    $want = 36 + $head + 8 + 12 * $s[1] + 2
    Check "$($s[0]): twelve rows of $($s[1]) DIPs" ($g.fit.fittingHeight -eq $want) "the height for all rows is $($g.fit.fittingHeight), expected $want"
    $r = $g.windowRect
    [Windows.Forms.Clipboard]::Clear()
    [G]::Click($r.x + 70, [int]($r.y + 36 + $head + 4 + 11.5 * $s[1])); Start-Sleep -Milliseconds 400
    Chord 0x11 0x43; Start-Sleep -Milliseconds 600
    $got = @([Windows.Forms.Clipboard]::GetFileDropList() | ForEach-Object { [IO.Path]::GetFileName($_) })
    Check "$($s[0]): a click in the last row takes the last file" (($got -join ',') -eq $names[11]) "copied: $($got -join ',')"
    Shot "$view-$($s[0])"
  }
}

Case 'end'
Check 'no error in the log' (@(PfLogErrors).Count -eq 0) "$(@(PfLogErrors) | Select-Object -First 2)"
Get-ChildItem $PfDesk -Filter 'gh380 *' | Remove-Item -Force
PfQuit
