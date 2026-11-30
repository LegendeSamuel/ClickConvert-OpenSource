# ClickConvert

ClickConvert adds a **Konvertieren...** command to the Windows 11 Explorer context menu. It converts selected files locally and does not upload them.

Copyright (C) 2026 LegendeSamuel. ClickConvert source is licensed under GPL-3.0-or-later; see [LICENSE](LICENSE).

## Status

The source is available under GPL-3.0-or-later. The tested `0.3.1` MSIX is an unsigned private pilot and is not a public release. Public prebuilt releases will follow after the bundled FFmpeg build and its corresponding-source materials are pinned and documented, and the MSIX is signed and verified on a clean Windows installation.

The UI is German-only. PDF-to-image conversion, frame picking, and editing or reordering saved presets are not implemented. See [`replica/features.csv`](replica/features.csv).

## Requirements

- Windows 11 (build 22000 or newer), x64
- Node.js, Rust with the MSVC toolchain, and Windows SDK (`makeappx`)
- FFmpeg available on `PATH` when building an MSIX

## Build and test

Run from the repository root:

```powershell
npm --prefix app ci
npm --prefix app run build

$env:CARGO_TARGET_DIR = Join-Path $env:LOCALAPPDATA 'ClickConvert\cargo-targets\app'
cargo test --manifest-path app\src-tauri\Cargo.toml
$env:CARGO_TARGET_DIR = Join-Path $env:LOCALAPPDATA 'ClickConvert\cargo-targets\menu'
cargo test --manifest-path app\menu\Cargo.toml

node replica\design\picker.test.mjs
powershell -NoProfile -ExecutionPolicy Bypass -File app\package\build-msix.ps1
```

`build-msix.ps1` copies the `ffmpeg.exe` found on `PATH` into the package. The build is not reproducible until that binary is pinned. The package is unsigned; local installation currently requires an Administrator PowerShell and `-AllowUnsigned`:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File app\package\install.ps1
```

To uninstall, run `app\package\uninstall.ps1` from an Administrator PowerShell. Converted files are not removed.

The Explorer integration should be tested on the target Windows version with a supported file, a mixed multi-selection, and the settings window. Automated tests do not exercise Explorer's actual package registration.

## Licensing

ClickConvert source is licensed under GPL-3.0-or-later. Third-party components retain their own licenses. FFmpeg is not included in this source repository; the packaging script copies a local binary. Anyone distributing a package must identify that exact FFmpeg build, comply with its license, and provide the corresponding-source materials required for that build. See [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
