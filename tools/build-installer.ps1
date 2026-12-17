# Build the release executable and package it with Inno Setup.
#
# Requires Inno Setup 6 (ISCC.exe). If ISCC is not on PATH or in a standard
# install location, point ISCC_PATH at it:
#
#   $env:ISCC_PATH = 'C:\path\to\ISCC.exe'
#   powershell -ExecutionPolicy Bypass -File tools\build-installer.ps1
#
# The package version comes from Cargo.toml.

$ErrorActionPreference = 'Stop'

$root = Split-Path -Parent $PSScriptRoot
Push-Location $root
try {
    $cargo = Get-Content (Join-Path $root 'Cargo.toml') -Raw
    $match = [regex]::Match($cargo, '(?ms)^\[package\].*?^version\s*=\s*"([^"]+)"')
    if (-not $match.Success) {
        throw 'Could not read the package version from Cargo.toml'
    }
    $version = $match.Groups[1].Value
    $numeric = [regex]::Match($version, '^(\d+)\.(\d+)\.(\d+)')
    if (-not $numeric.Success) {
        throw "Cargo.toml version '$version' is not a three-part version"
    }
    $numericVersion = "$($numeric.Groups[1].Value).$($numeric.Groups[2].Value).$($numeric.Groups[3].Value).0"

    cargo build --release
    if ($LASTEXITCODE -ne 0) {
        throw 'cargo build --release failed'
    }

    $iscc = $env:ISCC_PATH
    if (-not $iscc) {
        $cmd = Get-Command iscc -ErrorAction SilentlyContinue
        if ($cmd) {
            $iscc = $cmd.Source
        }
    }
    if (-not $iscc) {
        $candidates = @(
            "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe",
            "${env:ProgramFiles}\Inno Setup 6\ISCC.exe",
            "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe"
        )
        $iscc = $candidates | Where-Object { $_ -and (Test-Path $_) } | Select-Object -First 1
    }
    if (-not $iscc) {
        throw 'ISCC.exe not found. Install Inno Setup 6 or set ISCC_PATH.'
    }

    New-Item -ItemType Directory -Force -Path (Join-Path $root 'dist') | Out-Null
    & $iscc "/DAppVersion=$version" "/DAppVersionNumeric=$numericVersion" (Join-Path $root 'installer\rpdf.iss')
    if ($LASTEXITCODE -ne 0) {
        throw 'Inno Setup compilation failed'
    }
} finally {
    Pop-Location
}
