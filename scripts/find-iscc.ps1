# Shared by packaging and installer tests. Never downloads tools on a developer's PC.
function Find-Iscc([string]$Path = "") {
  if (-not $Path) { $Path = $env:ISCC }
  if (-not $Path) {
    $command = Get-Command ISCC.exe -ErrorAction SilentlyContinue
    if ($command) { $Path = $command.Source }
  }
  if (-not $Path) {
    # 7 wherever it is installed comes before 6: releases are built with 7.
    foreach ($edition in @("Inno Setup 7", "Inno Setup 6")) {
      foreach ($base in @($env:ProgramFiles, ${env:ProgramFiles(x86)}, (Join-Path $env:LOCALAPPDATA "Programs"))) {
        if ($base -and -not $Path) {
          $candidate = Join-Path $base "$edition/ISCC.exe"
          if (Test-Path -LiteralPath $candidate -PathType Leaf) { $Path = $candidate }
        }
      }
    }
  }
  if (-not $Path) { throw "Inno Setup 6.3+ or 7 is required. Install one or pass -Iscc <path-to-ISCC.exe>." }
  $resolved = (Get-Command $Path -ErrorAction Stop).Source
  # 6.3+ also understands `x64compatible`; older 6.x rejects it with an error of its own.
  $previous = $ErrorActionPreference
  $ErrorActionPreference = "Continue"
  $header = & $resolved /? 2>&1 | Out-String
  $ErrorActionPreference = $previous
  if ($header -notmatch 'Inno Setup ([67]) Command-Line Compiler') {
    throw "Expected Inno Setup 6.3+ or 7, got: $header"
  }
  return $resolved
}
