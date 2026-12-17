# tools/fxc-shim

A tiny drop-in replacement for the Windows SDK's `fxc.exe`, used only at build
time by GPUI's D3D11 renderer (`gpui_renderer_d3d11`), which compiles its HLSL
shaders during `cargo build`.

Windows itself ships the same shader compiler in `d3dcompiler_47.dll`, so this
shim implements the subset of the `fxc` command line that GPUI uses
(`/nologo /T /E /Fo /Od /Zi /O3`) and calls `D3DCompile`.

## Why

Installing the Windows SDK requires administrator rights and several gigabytes.
With this shim, a user-level GNU (or MSVC) Rust toolchain is enough to build a
fully working GPUI app on Windows.

## Build

The built `tools/bin/fxc.exe` is committed, so nothing needs to be done
ordinarily. To rebuild it after changing the shim:

```powershell
powershell -ExecutionPolicy Bypass -File tools\setup.ps1
```

## Notes

- The committed `fxc.exe` requires the .NET 10 runtime; rebuilding it with
  `tools/setup.ps1` requires the .NET SDK 10+.
- Requires Windows 10 or newer.
- Compiles to `*_4_1` profiles only, which is all GPUI needs.
- Warnings are forwarded to stderr, exactly like `fxc`.
