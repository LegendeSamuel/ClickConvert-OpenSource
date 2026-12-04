# ClickConvert

ClickConvert adds a **Konvertieren...** command to the Windows 11 File Explorer context menu. Select one or more supported files, choose an output format, and convert them locally with FFmpeg. ClickConvert does not upload the selected files.

Copyright (C) 2026 LegendeSamuel. The source is licensed under [GPL-3.0-or-later](LICENSE).

## Release status

[`v0.3.1`](https://github.com/LegendeSamuel/ClickConvert-OpenSource/releases/tag/v0.3.1) is a source-only release. It does not include an installable MSIX. Build an unsigned package yourself using the instructions below if you want to test the Explorer integration.

The MSIX build script copies `ffmpeg.exe` from your `PATH`, so the resulting package depends on the FFmpeg build installed on your machine. Do not redistribute a package until that exact build's license and corresponding-source requirements are met. The package is unsigned. Installing it requires an Administrator PowerShell. No signed public installer is currently provided.

## Features and current limits

- Converts common media formats and can extract an audio track from video.
- Can combine multiple images into one PDF and archive file selections as ZIP.
- The picker shows progress per file and can cancel a running job. Favorites and saved presets are available in Settings.
- The interface is currently German-only. PDF pages cannot yet be converted to images. Video conversion has no precise frame picker. Saved presets cannot yet be edited or reordered.

## Use in File Explorer

1. Right-click a supported file and choose **Konvertieren...** from the Windows 11 context menu.
2. Choose an output format in the picker. Multiple selected files are handled as one job, with progress shown per file.
3. Open Settings from the ClickConvert tray icon.

## Requirements

- Windows 11 x64
- Node.js and npm
- Rust with the MSVC toolchain and Visual Studio C++ Build Tools
- Windows SDK, including `makeappx.exe`, to build an MSIX
- FFmpeg on `PATH` to build an MSIX. It is not included in this repository.

## Build and test

Run these commands from the repository root:

```powershell
npm --prefix app ci
npm --prefix app run build

$env:CARGO_TARGET_DIR = Join-Path $env:LOCALAPPDATA 'ClickConvert\cargo-targets\app'
cargo test --manifest-path app\src-tauri\Cargo.toml

$env:CARGO_TARGET_DIR = Join-Path $env:LOCALAPPDATA 'ClickConvert\cargo-targets\menu'
cargo test --manifest-path app\menu\Cargo.toml

node replica\design\picker.test.mjs
```

The Cargo target directories are placed outside the repository to keep build output out of source control and avoid unnecessary OneDrive sync.

## Build and install a local MSIX

Install the requirements above, then run:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File app\package\build-msix.ps1
```

The package is written to `%TEMP%\clickconvert-msix\ClickConvert.msix`. To install it, open PowerShell **as Administrator** and run:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File app\package\install.ps1
```

To remove the package, run `app\package\uninstall.ps1` from an Administrator PowerShell. Converted files are not removed.

The Windows 11 Explorer integration requires a manual check after installation. Test the menu on a supported file and with a mixed selection. Open Settings from the tray icon. Automated tests do not exercise Explorer's package registration.

## Developer documentation

Architecture, design decisions, runbooks and the project history are documented in German: start with [AGENTS.md](AGENTS.md), then [docs/](docs/INDEX.md).

## Licensing

ClickConvert source is licensed under GPL-3.0-or-later. Third-party components retain their own licenses. FFmpeg is not included in this source repository. Read [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) before building or distributing a package.
