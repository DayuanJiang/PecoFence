# A run on a timer that takes a minute, with a program it started.
Set-Content 'C:\pf\run\qs\timed.pid' $PID
ping.exe -n 60 127.0.0.2 | Out-Null
