# 预览桌面 (Win+逗号) 时保持栅栏可见 (keepInDesktopPeek, GitHub #275; crates/app/src/desktop_peek.rs).
# Windows' desktop peek with a Notepad over the fences: with the setting off every window of ours goes
# with the others; on, each kind of fence stays with its shadow: a plain one, a folder, a note, a
# rolled-up one, one made after the switch, 「桌面」 arranged like the desktop, and after a restart.
# Between two virtual desktops the fences are then missing from the slide, which Settings says, and
# stand there again when it ends.
# Windows ends a peek when a person lets the Windows key go. The steps' own keys do not arrive while its
# window is in front (it belongs to a program with more rights), so Explorer is started again after each
# peek (ShellAgain, 13 s) and the key let go then: held on, it turned Ctrl+V of the next job into Win+V.
trap { PfTrap $_; continue }
$Dwm = 'HKCU:\Software\Microsoft\Windows\DWM'; $Adv = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced'
$PeekWas = (Get-ItemProperty $Adv).DisablePreviewDesktop
New-Item $Dwm -Force -ErrorAction SilentlyContinue | Out-Null
Set-ItemProperty $Dwm EnableAeroPeek 1 -Type DWord; Set-ItemProperty $Adv DisablePreviewDesktop 0 -Type DWord
CloseWindows
VdOnlyOne
$AnimWas = [Anim]::Get(); [Anim]::Set($true)
$Docs = "$PfRun\项目资料"; New-Item -ItemType Directory -Force $Docs | Out-Null
foreach ($n in '预算表.xlsx', '需求说明.docx', '周报.txt') { Set-Content "$Docs\$n" 'x' }
foreach ($n in '季度报表.txt', '会议纪要.txt') { Set-Content "$PfDesk\$n" 'x' }
PfStart -Lang 'zh-CN'
ClearPfNotices; CloseNotice | Out-Null
Pf settings set featureTips false | Out-Null; Pf settings set theme light | Out-Null
ClearFences | Out-Null
Pf fence create --title 工作 --rect '80,60,360,200' | Out-Null
foreach ($n in '季度报表.txt', '会议纪要.txt') { Pf item move "$PfDesk\$n" --to 工作 | Out-Null }
Pf fence create --title 项目资料 --portal $Docs --rect '480,60,360,200' | Out-Null
Pf fence create --tool note --title 便签 --text "周五前交报表`n[ ] 订会议室`n[x] 回邮件" --rect '880,60,300,200' | Out-Null
Pf fence create --title 收起的栅栏 --rect '80,300,300,200' | Out-Null
Pf fence roll 收起的栅栏 | Out-Null
# Docked at the right edge, one open beside its strip, one a strip.
Pf fence create --title 停靠展开 --rect '1240,330,280,200' | Out-Null; Pf fence create --title 停靠收起 --rect '1240,560,280,160' | Out-Null
foreach ($n in '停靠展开', '停靠收起') { Pf fence set $n dock right | Out-Null }
Start-Sleep -Milliseconds 1200; Pf fence unroll 停靠展开 | Out-Null
Start-Sleep -Seconds 1
# Where each window stands (24 px more for the shadow), and what is there with no window over it.
$KpAt = [ordered]@{ '工作' = 56, 36, 408, 248; '项目资料' = 456, 36, 408, 248; '便签' = 856, 36, 348, 248; '收起的栅栏' = 56, 276, 348, 80; '「桌面」' = 0, 390, 412, 300; '停靠' = 1220, 320, 380, 400 }
function KpTake() { $o = @{}; foreach ($k in $KpAt.Keys) { $a = $KpAt[$k]; $o[$k] = [Px]::Grab($a[0], $a[1], $a[2], $a[3]) }; return $o }
function KpDiff($a, $b) { $o = [ordered]@{}; foreach ($k in $KpAt.Keys) { $o[$k] = [math]::Round([Px]::Diff($a[$k], $b[$k], 0, 9999, 0, 9999), 1) }; return $o }
function KpText($d) { return (($d.Keys | ForEach-Object { "$_ $($d[$_])" }) -join ', ') }
function KpOn() { $h = [VD]::Find('LivePreview', $null); return ($h -ne [IntPtr]::Zero -and [VD]::Visible($h)) }
function KpWindow() { Start-Process notepad; for ($k = 0; $k -lt 40 -and -not (@([W]::Tops('Notepad')).Count); $k++) { Start-Sleep -Milliseconds 250 }; Start-Sleep -Milliseconds 700; $h = @([W]::Tops('Notepad'))[0]; [L]::MoveWindow($h, 40, 20, 1220, 620, $true) | Out-Null; [G]::Click(700, 400); ParkMouse 1000 700; Start-Sleep -Milliseconds 500 }
# Win+comma, what shows while the peek is on, and its end.
function KpPeek([string]$name) {
  KpWindow
  [L]::ScanKey(0x5B, 0x5B, $false); Start-Sleep -Milliseconds 80; [L]::ScanKey(0xBC, 0x33, $false); Start-Sleep -Milliseconds 60; [L]::ScanKey(0xBC, 0x33, $true)
  Start-Sleep -Milliseconds 1200
  $on = KpOn; $now = KpTake; Shot $name
  CloseWindows; ShellAgain; [G]::KeyUp(0x5B); ParkMouse 1000 700
  Check "$($name): Windows shows the desktop peek" $on ''
  return (KpDiff $KpBase $now)
}
ParkMouse 1000 700; Start-Sleep -Seconds 1
$KpBase = KpTake

Case 'the setting off, as every version since 0.1.1'
Check 'it is off by default' ((PfJson settings get).keepInDesktopPeek -eq $false) ''
$strips = @([W]::Tops('PecoFence.DockStrip')).Count
Check 'a docked fence stands open beside its strip, which is a window of its own' ($strips -ge 1) "$strips"
$d = KpPeek 'peek-off'
Check 'off: every fence goes with the windows' (@($d.Values | Where-Object { $_ -lt 1.5 }).Count -eq 0) (KpText $d)

Case 'on: the windows that are there, and one made afterwards'
Pf settings set keepInDesktopPeek true | Out-Null
$KpAt['新的栅栏'] = 396, 276, 348, 248
Pf fence create --title 新的栅栏 --rect '420,300,300,200' | Out-Null
ParkMouse 1000 700; Start-Sleep -Seconds 1; $KpBase = KpTake
$d = KpPeek 'peek-on'
Check 'on: every fence stays with its shadow' (@($d.Values | Where-Object { $_ -gt 0.5 }).Count -eq 0) (KpText $d)
Check 'the log says how many windows were marked' ([bool](PfLogAll | Where-Object { $_ -match 'fences in the desktop peek' -and $_ -match 'on=true' })) ''

Case 'after a restart'
PfStart -Lang ''
ParkMouse 1000 700; Start-Sleep -Seconds 2; $KpBase = KpTake
$d = KpPeek 'peek-restarted'
Check 'after a restart: every fence stays' (@($d.Values | Where-Object { $_ -gt 0.5 }).Count -eq 0) (KpText $d)

Case 'the slide between virtual desktops'
VdNew; VdLeft; ParkMouse 1000 700; Start-Sleep -Milliseconds 800
$a = $KpAt['工作']; $home0 = [Px]::Grab($a[0], $a[1], $a[2], $a[3])
function KpSlide([string]$name) {
  [G]::KeyDown(0x5B); [G]::KeyDown(0x11); Start-Sleep -Milliseconds 40; [G]::Press(0x27); [G]::KeyUp(0x11); [G]::KeyUp(0x5B)
  [Px]::Burst(0, $a[1], 1240, $a[3], 1200, 0)
  [Px]::Strip("$PfShots\$name.png", 4)
  $last = [Px]::Grab($a[0], $a[1], $a[2], $a[3])
  # Frames in which the words of the title rows show nowhere.
  $empty = @([Px]::Frames | Where-Object { [Px]::MaxInk($_, 0, 1239, 30, 50) -lt 60 }).Count
  Start-Sleep -Milliseconds 500; VdLeft; ParkMouse 1000 700; Start-Sleep -Milliseconds 500
  return @{ empty = $empty; frames = [Px]::Frames.Count; end = [math]::Round([Px]::Diff($home0, $last, 0, 9999, 0, 9999), 1) }
}
$s = KpSlide 'slide-on'
Check 'on: the fences are missing from the slide, as Settings says, and stand there when it ends' ($s.empty -ge 3 -and $s.end -lt 1.5) "$($s.empty) of $($s.frames) pictures without a fence, $($s.end) at the end"
Pf settings set keepInDesktopPeek false | Out-Null; Start-Sleep -Milliseconds 500
$s = KpSlide 'slide-off'
Check 'off again: the fences slide with the desktop' ($s.empty -eq 0 -and $s.end -lt 1.5) "$($s.empty) of $($s.frames) pictures without a fence, $($s.end) at the end"
VdOnlyOne

Case 'off again: the peek takes the fences too'
$d = KpPeek 'peek-off-again'
Check 'off again: every fence goes' (@($d.Values | Where-Object { $_ -lt 1.5 }).Count -eq 0) (KpText $d)
[Anim]::Set($AnimWas)
if ($null -ne $PeekWas) { Set-ItemProperty $Adv DisablePreviewDesktop $PeekWas -Type DWord } else { Remove-ItemProperty $Adv DisablePreviewDesktop -ErrorAction SilentlyContinue }
Remove-ItemProperty $Dwm EnableAeroPeek -ErrorAction SilentlyContinue
