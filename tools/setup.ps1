# One-time Windows setup for machines without the Windows SDK.
#
# GPUI's D3D11 renderer compiles its HLSL shaders during `cargo build` by running
# `fxc.exe`, which ships only with the Windows SDK. `tools/fxc-shim` is a small
# replacement that drives the shader compiler built into Windows itself, so this
# script builds it and points `GPUI_FXC_PATH` at it for the current user.
#
# Requires the .NET SDK (10+). Skip it entirely if you have the Windows SDK.
#
#   powershell -ExecutionPolicy Bypass -File tools\setup.ps1

$ErrorActionPreference = 'Stop'

$root = Split-Path -Parent $PSScriptRoot
$project = Join-Path $PSScriptRoot 'fxc-shim\FxcShim.csproj'
$out = Join-Path $PSScriptRoot 'bin'

Write-Host 'Building the fxc shim...'
dotnet publish $project -c Release -o $out --nologo -v quiet
if ($LASTEXITCODE -ne 0) {
    throw 'dotnet publish failed'
}

$fxc = (Resolve-Path (Join-Path $out 'fxc.exe')).Path
[Environment]::SetEnvironmentVariable('GPUI_FXC_PATH', $fxc, 'User')
$env:GPUI_FXC_PATH = $fxc

Write-Host ''
Write-Host "GPUI_FXC_PATH = $fxc"
Write-Host "Saved for your user account. From $root you can now run: cargo run"
