# Agent r10-unknowns: a helper beside a job: $Count top-level windows of one thread that stops answering its
# messages after two seconds (for $Seconds), the first of them 320 x 320 at $X, $Y, the rest small ones beside it.
param([int]$Count = 200, [int]$Seconds = 60, [int]$X = 1300, [int]$Y = 0)
Add-Type -AssemblyName System.Windows.Forms
Add-Type @'
using System.Runtime.InteropServices;
public static class Nap { [DllImport("kernel32.dll")] public static extern void Sleep(uint ms); }
'@
# The first window a hidden process shows stays hidden (the way it was started says so): one to take that.
$d = New-Object Windows.Forms.Form; $d.Show(); $d.Close()
$forms = @()
for ($i = 0; $i -lt $Count; $i++) {
  $f = New-Object Windows.Forms.Form
  $f.Text = "deaf $i"; $f.StartPosition = 'Manual'; $f.ShowInTaskbar = ($i -eq 0)
  if ($i -eq 0) { $f.Location = New-Object Drawing.Point($X, $Y); $f.Size = New-Object Drawing.Size(320, 320) }
  else { $f.Location = New-Object Drawing.Point((40 + ($i % 20) * 30), (500 + [int][math]::Floor($i / 20) * 24)); $f.Size = New-Object Drawing.Size(136, 39) }
  $f.Show(); $forms += $f
}
$until = (Get-Date).AddSeconds(2)
while ((Get-Date) -lt $until) { [Windows.Forms.Application]::DoEvents(); Start-Sleep -Milliseconds 20 }
Set-Content C:\pf\run\deaf-ready.txt "$PID" -Encoding ASCII
# Windows' own Sleep: PowerShell's wait would go on taking the messages that other programs send.
[Nap]::Sleep([uint32]($Seconds * 1000))
