# Installs code-analyzer on Windows (PowerShell 5.1 or later):
#   irm https://github.com/lordarcadius/code-analyzer/releases/latest/download/install.ps1 | iex
# Optional environment variables, set with $env:NAME = 'value' first:
#   CODE_ANALYZER_VERSION=0.2.0     install that release instead of the latest
#   CODE_ANALYZER_INSTALL_DIR=DIR   install into DIR (default: %LOCALAPPDATA%\Programs\code-analyzer)
#   CODE_ANALYZER_NO_MODIFY_PATH=1  never change the user PATH
#   CODE_ANALYZER_BASE_URL=URL      download the release files from URL instead of GitHub

# A script block, and throw rather than exit: under iex, exit would close the window.
& {
  Set-StrictMode -Version Latest
  $ErrorActionPreference = 'Stop'
  $ProgressPreference = 'SilentlyContinue'
  [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12

  $repo = 'lordarcadius/code-analyzer'
  $asset = 'code-analyzer-windows-x64.zip'
  $version = "$env:CODE_ANALYZER_VERSION".TrimStart('v')
  $base = if ($env:CODE_ANALYZER_BASE_URL) { $env:CODE_ANALYZER_BASE_URL.TrimEnd('/') }
          elseif ($version) { "https://github.com/$repo/releases/download/v$version" }
          else { "https://github.com/$repo/releases/latest/download" }
  $installDir = if ($env:CODE_ANALYZER_INSTALL_DIR) { $env:CODE_ANALYZER_INSTALL_DIR }
                else { Join-Path $env:LOCALAPPDATA 'Programs\code-analyzer' }

  switch ($env:PROCESSOR_ARCHITECTURE) {
    'AMD64' { }
    'ARM64' { Write-Host 'Note: installing the x64 build, which Windows on ARM runs emulated.' }
    default { throw "code-analyzer install: unsupported processor: $env:PROCESSOR_ARCHITECTURE" }
  }

  $label = if ($version) { $version } else { 'latest' }
  Write-Host "Downloading code-analyzer $label for windows-x64"
  $tmp = Join-Path ([IO.Path]::GetTempPath()) ('code-analyzer-' + [Guid]::NewGuid())
  New-Item -ItemType Directory -Path $tmp | Out-Null
  $exe = Join-Path $installDir 'code-analyzer.exe'
  try {
    try {
      Invoke-WebRequest -Uri "$base/SHA256SUMS" -OutFile "$tmp\SHA256SUMS" -UseBasicParsing
      Invoke-WebRequest -Uri "$base/$asset" -OutFile "$tmp\$asset" -UseBasicParsing
    } catch {
      throw "code-analyzer install: could not download from $base ($($_.Exception.Message)). Check the version and your connection."
    }

    $entry = Get-Content "$tmp\SHA256SUMS" | Where-Object { $_ -match "^[0-9a-f]{64}  $([regex]::Escape($asset))$" } | Select-Object -First 1
    if (-not $entry) { throw "code-analyzer install: SHA256SUMS has no entry for $asset" }
    $expected = $entry.Substring(0, 64)
    $actual = (Get-FileHash -Algorithm SHA256 -Path "$tmp\$asset").Hash.ToLower()
    if ($actual -ne $expected) {
      throw "code-analyzer install: checksum mismatch for $asset (expected $expected, got $actual). Nothing was installed."
    }

    Expand-Archive -Path "$tmp\$asset" -DestinationPath "$tmp\unpacked" -Force
    New-Item -ItemType Directory -Force -Path $installDir | Out-Null
    try {
      Copy-Item -Force -Path "$tmp\unpacked\code-analyzer.exe" -Destination $exe
    } catch {
      throw "code-analyzer install: could not write $exe. Close any running code-analyzer and try again."
    }
  } finally {
    Remove-Item -Recurse -Force -ErrorAction SilentlyContinue $tmp
  }

  $installed = & $exe --version
  if ($LASTEXITCODE -ne 0) { throw "code-analyzer install: the installed binary did not run: $exe" }
  Write-Host "Installed code-analyzer $installed to $exe"

  $userPath = [Environment]::GetEnvironmentVariable('Path', 'User')
  $entries = @("$userPath" -split ';' | Where-Object { $_ })
  if ($entries -notcontains $installDir) {
    Write-Host ''
    if ($env:CODE_ANALYZER_NO_MODIFY_PATH -eq '1') {
      Write-Host "$installDir is not on your PATH. Add it to run code-analyzer from any folder."
    } else {
      [Environment]::SetEnvironmentVariable('Path', (@($installDir) + $entries) -join ';', 'User')
      $env:Path = "$installDir;$env:Path"
      Write-Host "Added $installDir to your user PATH. Terminals that were already open need a restart to see it."
    }
  }

  Write-Host ''
  Write-Host 'Try it: cd <project>; code-analyzer --open'
}
