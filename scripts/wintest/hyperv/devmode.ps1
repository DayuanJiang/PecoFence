# run-hyperv.sh --devmode: Windows' developer mode on in the guest (the checkpoint takes it back),
# for steps that register a loose test package (tests/packaged-command.ps1).
& reg.exe add 'HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\AppModelUnlock' /v AllowDevelopmentWithoutDevLicense /t REG_DWORD /d 1 /f
