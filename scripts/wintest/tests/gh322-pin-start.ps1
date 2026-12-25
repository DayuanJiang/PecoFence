# GitHub #322 (0.5.5, Windows 11): 固定到“开始” chosen in the menu of a shortcut in a fence did nothing
# and said nothing. Windows runs that entry for Explorer alone: every other program gets "access
# is denied" (0x80070005), also through Explorer's own automation object (measured on build 26100:
# PecoFence's helper, a script, the desktop view's Shell.Application, the view's verb on its
# selection; only the click in Explorer's own menu pins). PecoFence cannot pin; it says so, and
# where it works: Windows' own desktop, which the tray menu shows (临时显示 Windows 桌面).
#   the entry is in the icon menu; chosen, Windows refuses it; PecoFence shows its notice and
#   writes the line; the shortcut is not pinned (if that check fails, Windows has changed its
#   rule and the notice is wrong)
trap { PfTrap $_; continue }
$PIN = 'Pin to Start|固定到.?开始'
function StartVerbs($lnk) {
  $sh = New-Object -ComObject Shell.Application
  $it = $sh.NameSpace((Split-Path $lnk)).ParseName((Split-Path $lnk -Leaf))
  if (-not $it) { return '(no such item)' }
  return (@($it.Verbs() | ForEach-Object { $_.Name -replace '&', '' }) | Where-Object { $_ -match 'Start|开始' }) -join ' / '
}
# The notices PecoFence handed to Windows and Windows took (the tray's own line).
function Notices() { return (LogCount 'tray: the taskbar answered what="?notice"? ok=true') }
Case 'setup'
$ws = New-Object -ComObject WScript.Shell
$lnk = Join-Path $PfDesk 'pin start.lnk'
$s = $ws.CreateShortcut($lnk); $s.TargetPath = 'C:\Windows\System32\charmap.exe'; $s.Save()
PfStart
Pf settings set featureTips false | Out-Null
ClearFences | Out-Null
Pf fence create --title PS --rect '500,200,400,220' | Out-Null
Start-Sleep -Seconds 2
Pf item move $lnk --to PS | Out-Null
Start-Sleep -Seconds 2
Log "Windows $([Environment]::OSVersion.Version); verbs before: [$(StartVerbs $lnk)]"

Case 'Pin to Start chosen in the icon menu'
$told0 = LogCount 'a Windows entry was refused: Windows pins to Start for Explorer alone'
$n0 = Notices
$menu = RClickItem 'PS' 'pin start'
Start-Sleep -Milliseconds 800
$texts = MenuTexts $menu
$has = $texts -match $PIN
Check 'the icon menu of a shortcut has Windows'' entry Pin to Start' $has "$texts"
if ($has) { $pt = MenuPoint $menu $PIN; [G]::Click($pt[0], $pt[1]) } else { CloseMenus }
$toast = 0
for ($i = 0; $i -lt 30 -and $toast -eq 0; $i++) { Start-Sleep -Milliseconds 200; $toast = (Notices) - $n0 }
Start-Sleep -Seconds 2
Shot 'notice'
$line = @(PfLogAll | Where-Object { $_ -match 'the chosen entry returned' }) | Select-Object -Last 1
$told = (LogCount 'a Windows entry was refused: Windows pins to Start for Explorer alone') - $told0
$v = StartVerbs $lnk
Check 'Windows refuses the entry to PecoFence''s helper (access is denied)' ("$line" -match '0x80070005') ("$line" -replace '^\S+\s+\S+\s+\S+\s+', '')
Check 'PecoFence says so: its notice comes, and the log has the line' ($told -ge 1 -and $toast -gt 0) "log lines: $told; notices Windows took: $toast"
Check 'the shortcut is not pinned (Windows'' rule; pinned here would make the notice wrong)' ($v -match $PIN -and $v -notmatch 'Unpin|取消固定') "verbs after: [$v]"

Case 'cleanup'
Remove-Item -LiteralPath $lnk -Force -ErrorAction SilentlyContinue
ClearFences | Out-Null
