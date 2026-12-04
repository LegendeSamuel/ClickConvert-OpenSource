# Bauen, testen, installieren

Stand: 04.12.2026
Vom frischen Klon bis zum installierten Paket und zurück. Alle Befehle aus dem Repo-Stamm, PowerShell.

## Voraussetzungen

Windows 11 x64, Node.js mit npm, Rust mit MSVC-Toolchain und Visual-Studio-C++-Build-Tools, Windows SDK (`makeappx.exe`), FFmpeg im `PATH` (für die Tests und das Paket).

## 1. Bauen und testen

```powershell
npm --prefix app ci
npm --prefix app run build

$env:CARGO_TARGET_DIR = Join-Path $env:LOCALAPPDATA 'ClickConvert\cargo-targets\app'
cargo test --manifest-path app\src-tauri\Cargo.toml

$env:CARGO_TARGET_DIR = Join-Path $env:LOCALAPPDATA 'ClickConvert\cargo-targets\menu'
cargo test --manifest-path app\menu\Cargo.toml

node replica\design\picker.test.mjs
```

Erwartet: `test result: ok. 31 passed` für die App, die DLL baut, `picker: ok`. Die App-Tests rufen ffmpeg wirklich auf und brauchen ein paar Sekunden.

## 2. Paket bauen (ohne Admin)

Vorher die Version in `app/package/AppxManifest.xml` (`Identity Version="…"`) erhöhen, wenn schon ein Paket installiert ist.

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File app\package\build-msix.ps1
```

Baut Frontend, App (`npx tauri build --no-bundle`) und DLL, kopiert `ffmpeg.exe` aus dem `PATH` dazu und packt mit `makeappx`. Ergebnis: `%TEMP%\clickconvert-msix\ClickConvert.msix` (rund 90 MB, fast alles ffmpeg). `-SkipBuild` packt nur neu.

## 3. Installieren (Admin)

PowerShell **als Administrator** öffnen:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File app\package\install.ps1
```

Das Skript entfernt ältere Pakete (`RingConvert`, `RingConvert.MenuSpike`), beendet laufende Instanzen, installiert mit `-AllowUnsigned` und startet die Tray-App.

## 4. Von Hand prüfen

Automatische Tests decken die Explorer-Registrierung nicht ab.

1. Rechtsklick auf ein Bild → „Konvertieren…“ steht im neuen Menü. Fehlt es: unter „Menü anpassen“ ClickConvert einschalten; bei unbekannten Dateitypen (zum Beispiel HTML) fehlt es absichtlich.
2. Ein Format wählen → Ergebnis liegt neben dem Original, das Fenster schließt sich nach „fertig“.
3. Mehrere Dateien, auch gemischt (Bild + Video) → eine Zeile pro Datei, Unpassendes „übersprungen“.
4. Regler-Symbol an einer Kachel → Optionen; „Als Preset speichern“ → Preset erscheint beim nächsten Mal.
5. Tray-Symbol → „Einstellungen…“ → Fenster mit Inhalt, die App reagiert weiter.

## 5. Entfernen

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File app\package\uninstall.ps1
```

Als Administrator. Konvertierte Dateien bleiben. Einstellungen und Log liegen in `%LOCALAPPDATA%\ClickConvert` und bleiben ebenfalls.

## Debuggen

- **Menü-DLL ohne Explorer prüfen:** `cargo build --release --bin verify --manifest-path app\menu\Cargo.toml`, dann `verify.exe <datei>` (mit gesetztem `CARGO_TARGET_DIR` wie oben). Aktiviert die installierte COM-Klasse wie Explorer, gibt Titel und Zustand aus (`state: 0` sichtbar, `2` ausgeblendet) und ruft Invoke auf.
- **Pipe direkt testen** (App muss laufen; holt das Fenster nach vorn):

  ```powershell
  $session = (Get-Process -Id $PID).SessionId
  $pipe = New-Object System.IO.Pipes.NamedPipeClientStream('.', "ClickConvert-$session", [System.IO.Pipes.PipeDirection]::Out)
  $pipe.Connect(3000)
  $json = '{"v":1,"paths":[' + (ConvertTo-Json 'C:\pfad\bild.png') + '],"cursor":[300,200]}'
  $b = [Text.Encoding]::UTF8.GetBytes($json); $pipe.Write($b, 0, $b.Length); $pipe.Dispose()
  ```

- **Trace-Ausgabe:** Der Debug-Build (`cargo build` in `app/src-tauri`) schreibt `[rc] …`-Zeilen auf stderr (Pipe angenommen/abgelehnt). Er lädt die Oberfläche vom Vite-Dev-Server; ohne `npm --prefix app run dev` bleibt das Fenster leer, die Rust-Seite lässt sich trotzdem prüfen.
- **Hänger:** Windows-Ereignisanzeige → Anwendung → „Application Hang“ / „MoAppHang“ mit `clickconvert.exe`.
- **Fehler bei Konvertierungen:** `%LOCALAPPDATA%\ClickConvert\logs\clickconvert.log`.
