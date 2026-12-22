# Unit tests of the workspace (built by unit.sh) in the desktop session: one check per test
# executable, with the failed test names in the detail.
Case 'sources'
$repo = (Get-Content "$PfExtra\repo-path.txt" -Raw).Trim()
$win = 'C:' + ($repo -replace '/', '\')
New-Item -ItemType Directory -Force $win | Out-Null
& tar.exe -xf "$PfExtra\src.tar" -C $win 2>&1 | Out-Null
Check 'sources unpacked for CARGO_MANIFEST_DIR' (Test-Path "$win\crates") $win

Case 'unit tests'
Set-Location "$PfExtra\exe"
# A test program opens at most one console window. pecofence.exe is a Windows subsystem program
# and so is the program of its unit tests: it has no console, so each console program a test
# starts without CREATE_NO_WINDOW gets a console of its own, and Windows hands that to Windows
# Terminal as a tab. A tab that arrives while that Terminal is closing (the tab before was its
# last) is closed with it, and the child ends with 0xC000013A before it has run: one unit run
# in 53 failed that way (2026-12-06), in a different test each time it was seen. Windows starts
# one OpenConsole.exe for each such console, and it stays as long as the child: they are
# counted while each test program runs. One alone has no other Terminal to meet (the platform
# tests drop files on a shortcut to powershell.exe, which the Shell starts with a console).
$consoles = [hashtable]::Synchronized(@{ exe = '' })
# The ones that are there already are not this job's (Windows Terminal leaves some behind).
foreach ($p in Get-Process OpenConsole -ErrorAction SilentlyContinue) { $consoles["pid $($p.Id)"] = 'earlier' }
$watch = [PowerShell]::Create().AddScript({ param($seen)
  while (-not $seen['stop']) {
    foreach ($p in Get-Process OpenConsole -ErrorAction SilentlyContinue) { if (-not $seen["pid $($p.Id)"]) { $seen["pid $($p.Id)"] = $seen['exe'] } }
    Start-Sleep -Milliseconds 50
  } }).AddArgument($consoles)
$watching = $watch.BeginInvoke()
foreach ($t in Get-ChildItem "$PfExtra\exe\*.exe") {
  $consoles['exe'] = $t.BaseName
  $out = & $t.FullName 2>&1 | Out-String
  $code = $LASTEXITCODE
  $out | Set-Content "$PfRun\$($t.BaseName).txt" -Encoding UTF8
  $sum = ($out -split "`n" | Where-Object { $_ -match '^test result:' }) -join ' | '
  $failed = ($out -split "`n" | Where-Object { $_ -match '^test .* FAILED$|^    \S+$' } | Select-Object -First 8) -join ' '
  Check $t.BaseName ($code -eq 0) "exit $code; $sum $failed"
}
$consoles['stop'] = 1; [void]$watch.EndInvoke($watching); $watch.Dispose()
$opened = @($consoles.Keys | Where-Object { $_ -like 'pid *' } | ForEach-Object { $consoles[$_] } | Where-Object { $_ -ne 'earlier' } | Group-Object)
$many = @($opened | Where-Object { $_.Count -gt 1 } | ForEach-Object { "$($_.Name) $($_.Count)" })
Log "console windows the test programs opened: $(($opened | ForEach-Object { "$($_.Name) $($_.Count)" }) -join ', ')"
$why = if ($many.Count) { "$($many -join ', '): a test there starts a console program without CREATE_NO_WINDOW" } else { '' }
Check 'no test program opened more than one console window' ($many.Count -eq 0) $why
Remove-Item -Recurse -Force 'C:\home' -ErrorAction SilentlyContinue
$PfAllowLogErrors = $true
