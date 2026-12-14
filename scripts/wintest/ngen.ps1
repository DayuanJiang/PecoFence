# scripts/wintest/ngen.ps1: compiles the .NET native images that wait in Windows' queue. box.sh fleet
# runs it on every box it launches and box.sh patch after the last round of updates.
# A .NET update makes the native images of the framework's own assemblies (mscorlib, System, ...)
# invalid and queues new ones; Windows compiles them in a later idle hour (its tasks ".NET Framework
# NGEN v4.0.30319" and "... 64"). An image made before that hour hands every box the invalid ones:
# each .NET program there runs without native images, Windows PowerShell among them, and nothing
# compiled them in a box's first 23 minutes.
# Measured 2026-12-15 on boxes from the image of 2026-12-12, made right after December's updates: a
# start of powershell.exe took 1.4 to 2.0 s, and 0.17 to 0.25 s after this script. What failed there:
# a script fence's run took 2.2 to 2.8 s, over the second after which its footer says that it runs
# (o2-tools D1), and a stand-in server written in PowerShell did not listen yet when PecoFence asked
# it (its two tries had failed 2.6 and 5.1 s after its start: plugin-migrate).
# How long: run alone on a box that had been read, 100 s for the 64-bit queue and 84 s for the 32-bit
# one; beside warm.ps1 on a new box about 330 s, and a fleet was ready after 491 to 495 s for 385 s.
# With nothing in the queue it takes no time.
$sw = [Diagnostics.Stopwatch]::StartNew()
$runs = foreach ($fw in 'Framework64', 'Framework') {
  $exe = "$env:windir\Microsoft.NET\$fw\v4.0.30319\ngen.exe"
  if (Test-Path $exe) {
    @{ fw = $fw; log = "C:\pf\ngen-$fw.log"; p = Start-Process $exe -ArgumentList 'executeQueuedItems' -WindowStyle Hidden -PassThru -RedirectStandardOutput "C:\pf\ngen-$fw.log" }
  }
}
$said = foreach ($r in $runs) {
  $r.p.WaitForExit()
  "$($r.fw) $(@(Get-Content $r.log -ErrorAction SilentlyContinue | Where-Object { $_ -match 'Compiling assembly' }).Count)"
}
'ngen: native images compiled from the queue: {0}; {1:N0} s' -f ($said -join ', '), $sw.Elapsed.TotalSeconds
