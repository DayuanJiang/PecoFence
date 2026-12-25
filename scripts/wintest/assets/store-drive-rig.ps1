# Rig for tests/store-other-drive.ps1 (GitHub #244), run once as Administrator on a throwaway test box
# (box.sh ssh cannot pass a file: copy this file and a Store package to C:\pkg, then
#   powershell -NoProfile -ExecutionPolicy Bypass -File C:\pkg\store-drive-rig.ps1).
# It makes: a D: partition of 8 GB cut from the box's own disk and a package volume on it; makeappx.exe and
# signtool.exe (the NuGet package Microsoft.Windows.SDK.BuildTools) in C:\pkg\bt; the Store package
# C:\pkg\pecofence-store.msix unpacked into C:\pkg\layout with its startup task taken out (nothing of a test
# package starts at sign-in); a test certificate C:\pkg\test-signing.pfx (password pecofence-test) that the box
# trusts; and one program twice, under D:\Users\pf\AppData\Local\Programs\WorkBuddy (hidden from a Store
# package on D:) and under D:\Apps\WorkBuddy (seen). The steps pack the layout with the build under test and
# sign it in pf's session: signtool fails over ssh (0x80090010).
$ErrorActionPreference = 'Continue'; $ProgressPreference = 'SilentlyContinue'
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
if (-not (Get-Volume -DriveLetter D -ErrorAction SilentlyContinue)) {
  $c = Get-Partition -DriveLetter C
  Resize-Partition -DriveLetter C -Size ($c.Size - 8GB)
  New-Partition -DiskNumber $c.DiskNumber -UseMaximumSize -DriveLetter D | Format-Volume -FileSystem NTFS -NewFileSystemLabel PFD -Confirm:$false | Out-Null
}
Get-Volume -DriveLetter D | ForEach-Object { "D: $($_.FileSystem) $([int]($_.Size / 1GB)) GB" }
if (-not (Get-AppxVolume | Where-Object { $_.PackageStorePath -like 'D:*' })) { Add-AppxVolume -Path D: | Out-Null }
Get-AppxVolume | ForEach-Object { "package volume $($_.PackageStorePath)" }
if (-not (Test-Path C:\pkg\bt)) {
  Invoke-WebRequest 'https://www.nuget.org/api/v2/package/Microsoft.Windows.SDK.BuildTools' -OutFile C:\pkg\bt.zip -UseBasicParsing
  Expand-Archive C:\pkg\bt.zip C:\pkg\bt -Force
}
$makeappx = (Get-ChildItem C:\pkg\bt -Recurse -Filter makeappx.exe | Where-Object { $_.FullName -match '\\x64\\' } | Select-Object -First 1).FullName
"tools: $makeappx"
Remove-Item C:\pkg\layout -Recurse -Force -ErrorAction SilentlyContinue
& $makeappx unpack /p C:\pkg\pecofence-store.msix /d C:\pkg\layout /o 2>&1 | Select-Object -Last 1
foreach ($f in 'AppxSignature.p7x', 'AppxBlockMap.xml', '[Content_Types].xml') { Remove-Item -LiteralPath "C:\pkg\layout\$f" -Force -ErrorAction SilentlyContinue }
$m = [IO.File]::ReadAllText('C:\pkg\layout\AppxManifest.xml')
$m = [regex]::Replace($m, '(?s)\s*<desktop:Extension Category="windows\.startupTask".*?</desktop:Extension>', '')
[IO.File]::WriteAllText('C:\pkg\layout\AppxManifest.xml', $m, (New-Object Text.UTF8Encoding($false)))
$x = [xml]$m
"layout: $($x.Package.Identity.Name) $($x.Package.Identity.Version); startup task left: $($m -match 'startupTask')"
if (-not (Test-Path C:\pkg\test-signing.pfx)) {
  $cert = New-SelfSignedCertificate -Type Custom -Subject ([string]$x.Package.Identity.Publisher) -KeyUsage DigitalSignature -FriendlyName 'PecoFence MSIX test signing' -CertStoreLocation 'Cert:\LocalMachine\My' -TextExtension @('2.5.29.37={text}1.3.6.1.5.5.7.3.3', '2.5.29.19={text}')
  Export-PfxCertificate -Cert $cert -FilePath C:\pkg\test-signing.pfx -Password (ConvertTo-SecureString -String 'pecofence-test' -Force -AsPlainText) | Out-Null
  Export-Certificate -Cert $cert -FilePath C:\pkg\test-signing.cer | Out-Null
  Remove-Item -LiteralPath ('Cert:\LocalMachine\My\' + $cert.Thumbprint)
  Import-Certificate -FilePath C:\pkg\test-signing.cer -CertStoreLocation Cert:\LocalMachine\TrustedPeople | ForEach-Object { "trusted: $($_.Thumbprint)" }
}
icacls C:\pkg /grant 'Users:(OI)(CI)RX' /T /Q | Select-Object -Last 1
foreach ($d in 'D:\Users\pf\AppData\Local\Programs\WorkBuddy', 'D:\Apps\WorkBuddy') {
  New-Item -ItemType Directory -Force "$d\en-US" | Out-Null
  Copy-Item C:\Windows\System32\notepad.exe "$d\WorkBuddy.exe" -Force
  Copy-Item C:\Windows\System32\en-US\notepad.exe.mui "$d\en-US\WorkBuddy.exe.mui" -Force
}
icacls D:\Users /grant 'Users:(OI)(CI)RX' /T /Q | Select-Object -Last 1
icacls D:\Apps /grant 'Users:(OI)(CI)RX' /T /Q | Select-Object -Last 1
