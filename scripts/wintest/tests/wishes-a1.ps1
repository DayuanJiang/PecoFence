# Small wishes built for 0.5.7 that show in Settings (a debug build: the page is read over CDP).
#   feedback #376: the fence picker at the top of 设置 › 栅栏 writes 「（空，已隐藏）」 behind a fence
#     that 为空时自动隐藏 keeps hidden now, and no longer once the fence holds an icon; of a group
#     of tabs hidden that way (feedback #377) every tab is marked;
#   feedback #281: 设置 › 关于 has the link 「更新内容」 beside the version; a click opens the
#     GitHub page of this version's release (the log's "open" line names it "release notes").
#   feedback #262: the tip of an icon writes the file's size by its magnitude, as File Explorer's
#     tip does (a file of 1,237,319 bytes: 1.17 MB; it was 1,209 KB);
#   feedback #326: a copy of the program with an empty file .portable beside it, started without
#     --portable, keeps its settings in the config folder beside it (the log's "config loaded" line).
# Pictures: wish-262-tip.png, wish-376-picker.png (the picker with the hidden fence chosen) and
# wish-281-about.png.
function SettingsShot([string]$name) {
  $r = Rect ([G]::FindWindowW('PecoFence.Settings', [NullString]::Value)); Start-Sleep -Milliseconds 500
  (Crop $name $r.L $r.T ($r.R - $r.L) ([math]::Min(420, $r.B - $r.T))).Dispose()
}
function Options() { return @(Js "[...document.querySelectorAll('#fenceSel option')].map(o => o.textContent)") }

Case 'setup'
CloseWindows
DeskFile 'wish 报告.txt' | Out-Null
[IO.File]::WriteAllBytes("$PfDesk\wish 数据.bin", (New-Object byte[] 1237319))
Check 'a debug build (the page is reached over CDP)' $PfDebugBuild
$env:PECOFENCE_WEBVIEW_ARGS = '--remote-debugging-port=9352'
PfStart -Lang zh-CN
Start-Sleep -Seconds 2
Pf settings set theme light | Out-Null
ClearFences | Out-Null
Pf fence create --title '工作文档' --rect '1180,80,340,200' | Out-Null
Pf fence create --title '临时文件' --rect '1180,300,340,200' | Out-Null
Pf fence set '临时文件' hideWhenEmpty true | Out-Null
Start-Sleep -Seconds 2

Case 'feedback #262: the tip of an icon writes the size by its magnitude'
$big = @(@(TJson item list --fence '桌面') | Where-Object { $_ -and $_.name -like 'wish 数据*' })[0].name
$pt = ItemPt '桌面' $big
[G]::MoveTo(700, 700); Start-Sleep -Milliseconds 300
[G]::MoveTo($pt[0], $pt[1]); Start-Sleep -Milliseconds 100; [G]::MoveTo($pt[0] + 1, $pt[1])
$tip = ''
for ($k = 0; $k -lt 24 -and $tip -notmatch '大小'; $k++) {
  Start-Sleep -Milliseconds 250
  $tip = @(ProcTops 'tooltips_class32' 'pecofence' | ForEach-Object { try { [Windows.Automation.AutomationElement]::FromHandle($_).Current.Name } catch { '?' } }) -join ' / '
}
Check 'a file of 1,237,319 bytes: 大小: 1.17 MB' ($tip -match '大小: 1\.17 MB') "tip: $($tip -replace '\s+', ' ')"
(Crop 'wish-262-tip' 0 40 560 300).Dispose()
[G]::MoveTo(700, 700); Start-Sleep -Milliseconds 300

Case 'feedback #376: the picker marks a fence hidden while empty'
Check 'settings open over CDP' (PfSettings)
PageClick 'nav a[data-page=fences]'; Start-Sleep -Milliseconds 700
$o = Options
$hidden = @($o | Where-Object { $_ -like '临时文件*' })[0]; $shown = @($o | Where-Object { $_ -like '工作文档*' })[0]
Check 'the empty fence that hides is marked, the other is not' ($hidden -eq '临时文件（空，已隐藏）' -and $shown -eq '工作文档') "options: $($o -join ' | ')"
Js "(() => { const e = document.querySelector('#fenceSel'); e.value = '$((FenceGet '临时文件').id)'; e.dispatchEvent(new Event('change', { bubbles: true })); return true; })()" | Out-Null
Start-Sleep -Milliseconds 600
SettingsShot 'wish-376-picker'
Pf item move "$PfDesk\wish 报告.txt" --to '临时文件' | Out-Null
Start-Sleep -Seconds 2
$o = Options
Check 'with an icon in it the fence shows again and its mark is gone' (@($o | Where-Object { $_ -eq '临时文件' }).Count -eq 1) "options: $($o -join ' | ')"
# With feedback #377 a group of tabs hides while every tab is empty and has the option: each
# of its tabs is marked, the host's and the others'.
Pf fence create --title '组甲' --rect '1180,520,340,160' | Out-Null
Pf fence create --title '组乙' --rect '820,520,340,160' | Out-Null
Pf fence merge '组乙' --into '组甲' | Out-Null
Pf fence set '组甲' hideWhenEmpty true | Out-Null
Pf fence set '组乙' hideWhenEmpty true | Out-Null
Start-Sleep -Seconds 2
$o = Options
$group = @($o | Where-Object { $_ -like '组*' })
Check 'every tab of a group of tabs hidden while empty is marked' ($group.Count -eq 2 -and @($group | Where-Object { $_ -like '*（空，已隐藏）' }).Count -eq 2) "options: $($o -join ' | ')"

Case 'feedback #281: 更新内容 on 关于'
PageClick 'nav a[data-page=about]'; Start-Sleep -Milliseconds 700
$link = Js "(() => { const e = document.getElementById('releaseNotes'); return e ? e.textContent + ' | ' + (e.getClientRects().length > 0) : 'none'; })()"
SettingsShot 'wish-281-about'
Check 'the link 更新内容 stands beside the version' ($link -eq '更新内容 | true') "$link"
Js "document.getElementById('releaseNotes')?.click(), true" | Out-Null
$opened = PfWaitLog 'what="?release notes"?.*ok=true' 30
Check 'a click opens the release page: Windows took the address' ([bool]$opened) "$opened"
Start-Sleep -Seconds 3
CloseWindows
Check 'no errors in the log' (@(PfLogErrors).Count -eq 0) ((PfLogErrors) -join ' | ')

Case 'feedback #326: a marker file makes a copy portable'
PfQuit
# With a debug build only: a release build that does not know the marker would start as an
# installed copy and write its startup entry.
if ($PfDebugBuild) {
  $zip = "$PfRun\zipcopy"
  Remove-Item $zip -Recurse -Force -ErrorAction SilentlyContinue
  New-Item -ItemType Directory -Force $zip | Out-Null
  Copy-Item "$PfBin\*" $zip -Force
  Set-Content "$zip\.portable" ''
  $env:PECOFENCE_INSTANCE = 'wishzip'
  $p = Start-Process "$zip\pecofence.exe" -ArgumentList '--no-hide-icons', '--exit-after', '6000' -WorkingDirectory $zip -PassThru
  $p.WaitForExit(40000) | Out-Null
  $env:PECOFENCE_INSTANCE = $PfInst
  $line = @(Get-Content "$env:LOCALAPPDATA\PecoFence\pecofence.wishzip.log" -Encoding UTF8 -ErrorAction SilentlyContinue | Where-Object { $_ -match 'config loaded' }) | Select-Object -Last 1
  Check 'started without --portable, the copy reads its settings beside the program, by the marker' ($line -and $line.Contains("$zip\config") -and $line -match 'folder_from="?portable' -and $line -match 'portable_by="?\.portable') "$line"
} else { Check 'the copy is started only from a debug build' $false 'not started' }
