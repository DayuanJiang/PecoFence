# The menus in Windows 11's look on a Windows without File Explorer's icon files, or with some of them
# (their folder is not in Microsoft's documentation): a row whose file is not there, or is no picture, has
# the icon font's grey glyph, every row keeps its icon and its command, and the log says how many files
# there were. PECOFENCE_TEST_MENU_ICONS (debug builds) names the folder PecoFence reads instead of
# Windows'. The icons that are Windows' own: icon-menu-w11.
trap { PfTrap $_; continue }
$Own = "$env:WINDIR\SystemApps\MicrosoftWindows.Client.FileExp_cw5n1h2txyewy\FileExplorerExtensions\Assets\images\contrast-standard\theme-light"
$Icons = Join-Path $env:TEMP 'pf-menu-icons'

# The pixels of a square around x, y: how many are not the background, and how many are blue.
function Ink($x, $y, $r) {
  $ink = 0; $blue = 0; $b = [Px]::Grab($x - $r, $y - $r, 2 * $r, 2 * $r); $bg = $b.GetPixel(0, 0)
  for ($i = 0; $i -lt 2 * $r; $i++) { for ($j = 0; $j -lt 2 * $r; $j++) { $c = $b.GetPixel($i, $j); if ([math]::Abs($c.G - $bg.G) -gt 40 -or [math]::Abs($c.R - $bg.R) -gt 40) { $ink++ }; if ($c.B - $c.R -gt 60) { $blue++ } } }
  $b.Dispose(); return [pscustomobject]@{ ink = $ink; blue = $blue }
}
# The icons of the five buttons and of the rows with one, by name.
function IconsOf($m) {
  [G]::MoveTo(1300, 700); Start-Sleep -Milliseconds 300
  $rows = @(MenuRows $m | Where-Object { $_.text }); $open = @($rows | Where-Object { $_.text -match '^Open ~' }) | Select-Object -First 1
  $b = @($rows | Where-Object { ($_.B - $_.T) -lt 0.7 * ($open.B - $open.T) }); $top = ($b | ForEach-Object { $_.T } | Measure-Object -Minimum).Minimum
  $of = [ordered]@{}; $i = 0
  foreach ($one in $b) { $w = ($one.R - $one.L) / $b.Count; $of[($one.text -split ' ~ ')[0]] = Ink ([int]($one.L + $w * ($i++ + 0.5))) ($top + 17) 8 }
  foreach ($row in $rows | Where-Object { $_.text -match '^(Open file location|Move to fence|Remove from fence|Copy as path|Properties)' }) { $of[($row.text -split ' ~ ')[0]] = Ink ($row.L + 20) ([int](($row.T + $row.B) / 2)) 8 }
  return $of
}
function Say($of) { return (($of.Keys | ForEach-Object { "$_ $($of[$_].ink)/$($of[$_].blue)" }) -join ', ') }
function Start-With($what) {
  $env:PECOFENCE_TEST_MENU_ICONS = $Icons; PfStart; Remove-Item Env:\PECOFENCE_TEST_MENU_ICONS
  Pf settings set featureTips false | Out-Null; Pf settings set menuStyle windows11 | Out-Null
  Start-Sleep -Seconds 2
  ClearFences | Out-Null
  Pf fence create --title BM --rect '300,120,460,300' | Out-Null; Start-Sleep -Seconds 1
  Pf item move (Join-Path $PfDesk 'report.docx') --to BM | Out-Null; Start-Sleep -Milliseconds 800
  $p = ItemPt BM 'report.docx'; [G]::RClick($p[0], $p[1]); $m = MenuWin 8; Start-Sleep -Milliseconds 500
  $said = "$(PfLogAll | Where-Object { $_ -match 'menu icons:' } | Sort-Object | Select-Object -Last 1)"
  Shot $what
  return @{ menu = $m; said = $said }
}

Case 'no folder'
Set-Content -LiteralPath (Join-Path $PfDesk 'report.docx') 'x'
if (Test-Path $Icons) { Remove-Item -LiteralPath $Icons -Recurse }
$s = Start-With 'no-folder'; $of = IconsOf $s.menu
Check 'the log says so' ($s.said -match ' files=0 ' -and $s.said -match ' drawn=0 ') $s.said
Check 'every button and row has the icon font''s glyph' ($of.Count -ge 9 -and -not @($of.Values | Where-Object { $_.ink -lt 8 -or $_.blue }).Count) "ink/blue: $(Say $of)"
[Windows.Forms.Clipboard]::Clear(); [G]::Press(0x43); Start-Sleep -Milliseconds 700
Check 'and its command: the letter C copies' ((ClipEffect) -eq 5) "effect $(ClipEffect)"
PfQuit

Case 'one file, and one that is no picture'
New-Item -ItemType Directory -Force "$Icons\theme-light" | Out-Null
Copy-Item -LiteralPath "$Own\windows.cut.svg" "$Icons\theme-light"
Set-Content -LiteralPath "$Icons\theme-light\windows.copy.svg" 'no picture'
$s = Start-With 'one-file'; $of = IconsOf $s.menu; CloseMenus
Check 'the log says so' ($s.said -match ' files=2 ' -and $s.said -match ' drawn=1 ') $s.said
Check 'Cut has Windows'' own icon' ($of['Cut'].blue -gt 5) "ink/blue: $(Say $of)"
Check 'every other one has the icon font''s glyph' ($of.Count -ge 9 -and -not @($of.Keys | Where-Object { $_ -ne 'Cut' -and ($of[$_].ink -lt 8 -or $of[$_].blue) }).Count) "ink/blue: $(Say $of)"

Case 'cleanup'
PfQuit
Remove-Item -LiteralPath $Icons -Recurse
