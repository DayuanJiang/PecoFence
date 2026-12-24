# <swiftbar.type>streamable</swiftbar.type>
# Reads its input to the end, then takes 0.7 s to remove the file it keeps only while it runs.
# tidy.log has a line for each step.
$d = 'C:\pf\run\qs'
Set-Content "$d\tidy.pid" $PID
Set-Content "$d\tidy.open" 'only while it runs'
Add-Content "$d\tidy.log" "start $PID"
'the script that tidies up runs'
while ($null -ne [Console]::In.ReadLine()) { }
Set-Content "$d\tidy.asked" ([DateTime]::UtcNow.ToString('o'))
Add-Content "$d\tidy.log" 'asked'
Start-Sleep -Milliseconds 700
Remove-Item "$d\tidy.open"
Add-Content "$d\tidy.log" 'removed'
