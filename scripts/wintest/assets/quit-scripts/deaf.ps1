# <swiftbar.type>streamable</swiftbar.type>
# Never reads its input and never ends.
Set-Content 'C:\pf\run\qs\deaf.pid' $PID
while ($true) { "it is $((Get-Date).Second)"; Start-Sleep -Seconds 1 }
