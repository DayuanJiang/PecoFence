# scripts/wintest/job.ps1: what PFJob runs in pf's desktop session. run.sh puts a two-line
# C:\pf\job.ps1 on the box that sets $PfSteps and dot-sources this file.
# An error in any step line is recorded as a failed check of the current case, and the job goes
# on with the next line, so one broken step does not cost the rest of the run.
trap {
  $where = "$(Split-Path -Leaf $_.InvocationInfo.ScriptName):$($_.InvocationInfo.ScriptLineNumber)"
  if (Get-Command Check -ErrorAction SilentlyContinue) { Check 'no error' $false "$($_.Exception.Message) at $where" }
  else { "harness`tjob`tFAIL`t$($_.Exception.Message) at $where" | Add-Content C:\pf\run\results.tsv -Encoding UTF8 }
  continue
}
. C:\pf\kit\lib.ps1
. C:\pf\kit\guard.ps1
. C:\pf\kit\modguard.ps1
# Shift, Ctrl and Alt are up when a job starts: steps that stopped between a key going down and
# coming up leave it down for the session (2026-11-28: a held Shift made the next job's Delete a
# permanent delete and its Ctrl+Z no undo).
foreach ($vk in 0x10, 0x11, 0x12) { [G]::KeyUp($vk) }
# Explorer's keyboard holder of the Start menu (StartAndCortanaFocusHoldingTank, a window without a size in
# the shell's own band): on some boxes Explorer has it from the sign-in on, until the Start menu is opened
# for the first time (3 of 23 boxes fresh from the image on the morning of 2026-12-15, 3 of 4 in each of
# two fleets the evening before; none after a restart of six boxes). While it
# is there, Windows gives it the foreground whenever the window in front goes away (a property sheet or a
# note's editor closed, a fence deleted, PecoFence quit), Search's hidden window takes it from there, and a
# fence that asks for the keyboard back is refused: desktop-input-A and owner-tools-A failed on such a box,
# in whatever job came after the first window that closed. A click on the desktop moves the foreground and
# leaves the holder (the next closed window brings it back); the Start menu opened and closed once takes
# the holder away for the session, which is why a box that had run jobs before passed. So that is done
# here, before the check of the foreground below.
$holder = [G]::FindWindowW('StartAndCortanaFocusHoldingTank', [NullString]::Value)
if ($holder -ne [IntPtr]::Zero) {
  [G]::Press(0x5B)
  for ($i = 0; $i -lt 50 -and (Fg) -notmatch "^Windows\.UI\.Core\.CoreWindow '(Start|Search)'"; $i++) { Start-Sleep -Milliseconds 100 }
  $opened = Fg
  Start-Sleep -Milliseconds 500
  [G]::Press(0x1B)
  for ($i = 0; $i -lt 30 -and (Fg) -match '^Windows\.UI\.Core\.CoreWindow'; $i++) { Start-Sleep -Milliseconds 100 }
  Start-Sleep -Milliseconds 300
  $left = [G]::FindWindowW('StartAndCortanaFocusHoldingTank', [NullString]::Value) -ne [IntPtr]::Zero
  Log "the Start menu's keyboard holder was there (Explorer's, from the sign-in until Start is opened once): Start was opened ($opened) and closed with Esc; the holder is $(if ($left) { 'still there' } else { 'gone' }); in front now: $(Fg)"
}
# And a window that shows has the foreground. After a job in which Windows showed a notification,
# PecoFence's quit left the foreground with the notifications' window (Windows.UI.Core.CoreWindow
# 'New notification', visible to IsWindowVisible and cloaked): every job after stress-fileops
# started that way, a press on a fence then did not give it the keyboard, and 17 checks of
# stress-dndin and the setup of stress-fileops-L failed (2026-11-28). A click on the bare desktop
# gives the foreground to the desktop.
# The notice itself can still be on screen then, and that window shows: Windows counts a notice's
# seconds only while the PC is used, so one of polish-undo-D stayed 95 s on ec2-31, and the next
# job, runas-menu, pressed Ctrl+Shift+Enter on a fence that never got the keyboard (2026-11-28).
# So the notifications' window in front counts too, whether it shows or not, and PecoFence's
# notice is taken off the screen first.
$front = [L]::GetForegroundWindow()
$frontShows = [W]::Shows($front)
$frontNotice = [L]::Cls($front) -eq 'Windows.UI.Core.CoreWindow'
if ($front -ne [IntPtr]::Zero -and ($frontNotice -or -not $frontShows)) {
  Log "foreground: $([L]::Cls($front)) '$([L]::Text($front))' had it (on screen: $frontShows): the bare desktop is clicked"
  if ($frontNotice -and $frontShows) { ClearPfNotices; Start-Sleep -Milliseconds 500 }
  DeskClick | Out-Null
}
# Windows' desktop as in a session in which Win+D was never pressed: what an earlier job left
# raised is put back, and the log says so (lib.ps1, DesktopBack).
DesktopBack 'at the start of this job' | Out-Null
# An EC2 box's desktop starts every job with only the two shortcuts the box came with. What an
# earlier job left (a job that was stopped, files moved there with an older creation time, which
# the cleanup at the end of this file does not see) shows up in this job's fences (2026-11-12:
# forty left files made the desktop fence 822 px tall, and it pushed the fence under test).
# A Hyper-V guest's desktop is left as it is: only the EC2 boxes have these shortcuts.
# The box is known by its maker: the two shortcuts can be gone (ec2-2 had lost them, nothing was
# cleaned there from then on, and on 2026-11-13 three files of the evening before made two lines
# of the release suite fail).
$onEc2 = (Get-CimInstance Win32_ComputerSystem -ErrorAction SilentlyContinue).Manufacturer -eq 'Amazon EC2'
# Windows' UI effects: an older kit's [Anim]::Set($false) wrote them into pf's profile as off (lib.ps1), and
# with the profile's bit off, menu animation, menu fade and drop shadows cannot be switched on. The profile is
# read, not the session: an RDP session answers "off" at its start whatever the profile says. Only on an EC2
# box: on a PC they are the owner's own setting.
$uiMask = (Get-ItemProperty 'HKCU:\Control Panel\Desktop' -ErrorAction SilentlyContinue).UserPreferencesMask
if ($onEc2 -and $uiMask -and $uiMask.Count -ge 4 -and -not ($uiMask[3] -band 0x80)) {
  [Anim]::UiEffectsOn()
  Log 'UI effects were off in the profile (what an earlier job left): on again'
}
if ($onEc2 -or (Test-Path -LiteralPath (Join-Path $PfDesk 'EC2 Feedback.url'))) {
  Get-ChildItem -LiteralPath $PfDesk -Force -ErrorAction SilentlyContinue |
    Where-Object { $_.Name -ne 'desktop.ini' -and $_.Name -notlike 'EC2 *.url' } |
    ForEach-Object {
      Log "desktop: removing what an earlier job left: $($_.Name)"
      Remove-Item -LiteralPath $_.FullName -Recurse -Force -ErrorAction SilentlyContinue
    }
  # The same for Windows' two colour modes, the one for apps and the one for Windows itself
  # (the taskbar), which PecoFence follows by default. A value that is 0 or gone reads as dark
  # there: Windows itself answers "dark" for a missing SystemUsesLightTheme, and PecoFence's
  # fences, cards and search box turn dark with it (2026-11-13: a steps file emptied the key on
  # two boxes, and every later job there had a dark search box). Steps that want dark set it
  # themselves.
  $themeKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize'
  if (-not (Test-Path -LiteralPath $themeKey)) { New-Item -Path $themeKey -Force | Out-Null }
  foreach ($mode in 'AppsUseLightTheme', 'SystemUsesLightTheme') {
    $was = (Get-ItemProperty -Path $themeKey -ErrorAction SilentlyContinue).$mode
    if ($was -ne 1) {
      Log "colour mode: $mode was '$was' (what an earlier job left): set to 1, light"
      Set-ItemProperty -Path $themeKey -Name $mode -Value 1 -Type DWord
    }
  }
  # And for the places of Windows' own desktop icons: steps that place them (free-placement,
  # stress-dndin) can leave one in the middle of the desktop. It is hidden while PecoFence runs,
  # but a press where it stands does not bring the desktop to the front (Explorer takes it for a
  # press on the icon), so a rectangle FreeRect puts there is never drawn (2026-11-28: the Recycle
  # Bin stood at 364,520 on ec2-36 and polish-paste B8 made no fence). Windows packs them into
  # their columns again when 自动排列图标 is switched on for a moment.
  try {
    . C:\pf\kit\deskicons.ps1
    # And for Windows' file change notices: a process that died inside one of Windows' file
    # operations (shellext-crash: the shell helper, in a copy hook, while a folder on the
    # desktop is deleted; a build from before 2026-12-08 never let them go) left them held
    # back, once per death, for the rest of Explorer's run: Windows' desktop then lists no new
    # file and keeps the rows of files that are gone (keys-D failed on such a box: the typed
    # name selected another file, which Delete deleted). A resume with nothing held changes
    # nothing, so they are resumed at every job's start; rows of files that are gone say that
    # it was needed, and the view is refreshed.
    [DeskIcons]::ResumeNotices(64)
    $stale = @([DeskIcons]::List() | Where-Object { $p = ($_ -split '\|')[0]; $p -like '?:\*' -and -not (Test-Path -LiteralPath $p) })
    if ($stale.Count) {
      Log "desktop: Windows' desktop still listed $($stale.Count) files that are gone (its file change notices were held back by an earlier job's process that died inside a file operation): resumed and refreshed"
      [DeskIcons]::Refresh(); Start-Sleep -Milliseconds 800
    }
    $cx = [int](([DeskIcons]::Spacing() -split ',')[0]); $cy = [int]((([DeskIcons]::Spacing() -split ',')[1] -split ' ')[0])
    $outOfColumn = @([DeskIcons]::List() | Where-Object { [int](($_ -split '\|')[1]) -ge $cx })
    # And a first column with an empty cell in it (2026-12-08: on ec2-9 the Recycle Bin stood at the
    # column's foot, on ec2-2 the column began one cell down, and offer-rectangle's case I, which
    # draws below the lowest of Windows' icons, failed there and passed on the image's layout).
    $ys = @([DeskIcons]::List() | ForEach-Object { [int](($_ -split '\|')[2]) } | Sort-Object)
    $gap = $false
    for ($i = 0; $i -lt $ys.Count; $i++) { if ($ys[$i] - $(if ($i) { $ys[$i - 1] } else { -$cy / 2 }) -gt $cy * 1.5) { $gap = $true } }
    if (($outOfColumn.Count -or $gap) -and -not ([DeskIcons]::Flags() -band 1)) {
      Log "desktop: Windows' icons an earlier job left out of the first column or with an empty cell between them are packed again: $(([DeskIcons]::List() | ForEach-Object { ($_ -split '\|')[3] + ' ' + ($_ -split '\|')[1] + ',' + ($_ -split '\|')[2] }) -join '; ')"
      [DeskIcons]::SetFlags(1, 1) | Out-Null; Start-Sleep -Milliseconds 700
      [DeskIcons]::SetFlags(1, 0) | Out-Null; Start-Sleep -Milliseconds 300
    }
  } catch { Log "desktop: Windows' icon places unreadable: $_" }
}
. $PfSteps
Case 'end'
if (PfAlive) { PfQuit }
# Steps that end with [Anim]::Set($false) leave the other animation settings as they found them.
[Anim]::Leave()
# Steps that pressed Win+D leave the desktop as they found it (lib.ps1, DesktopBack).
DesktopBack 'at the end of this job' | Out-Null
# What the steps put on the desktop goes again: left there, it shows up in the next job's fences
# (2026-11-12: a file copied by an earlier job read as "Ctrl+drag makes a copy").
Get-ChildItem -LiteralPath $PfDesk -Force -ErrorAction SilentlyContinue |
  Where-Object { $_.CreationTime -ge $PfJobStart } |
  ForEach-Object { Remove-Item -LiteralPath $_.FullName -Recurse -Force -ErrorAction SilentlyContinue }
# Defender's machine-learning detections sometimes take an unsigned test build (or a kit script)
# away mid-run; then most checks fail for that one reason. Say so in one row.
try {
  $det = @(Get-MpThreatDetection -ErrorAction Stop | Where-Object { $_.InitialDetectionTime -ge $PfJobStart -and ($_.Resources -join ' ') -match 'C:\\pf\\' })
  $names = @($det | ForEach-Object { (Get-MpThreat -ThreatID $_.ThreatID -ErrorAction SilentlyContinue).ThreatName } | Sort-Object -Unique) -join ', '
  $what = (($det | ForEach-Object { "$($_.InitialDetectionTime.ToString('HH:mm:ss')) $($_.Resources -join '; ')" }) -join ' || ')
  Check 'Windows Defender left the test files alone' ($det.Count -eq 0) "$what $(if ($names) { "($names)" })"
} catch { Log "Defender detections unreadable: $_" }
if (@(PfLogFiles).Count -eq 0) { Log 'no app log in this job: the app log check is skipped' }
elseif (-not $PfAllowLogErrors) {
  $errs = @(PfLogErrors)
  Check 'app log has no ERROR or panic line' ($errs.Count -eq 0) ("$(@(PfLogFiles).Count) logs; " + (($errs | Select-Object -First 3) -join ' | '))
}
GuardCheck
ModGuardCheck
Set-Content C:\pf\run\done.txt 'done'
