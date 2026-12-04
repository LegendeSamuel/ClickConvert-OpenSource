# ClickConvert – Einstieg für Agents

Stand: 04.12.2026
Was ein neuer Agent (oder Mensch) braucht, um an ClickConvert weiterzuarbeiten. Details stehen in [`docs/`](docs/INDEX.md).

## Was es ist

ClickConvert hängt einen Eintrag **„Konvertieren…“** in das neue Kontextmenü des Windows-11-Explorers. Ein Klick öffnet ein kleines Auswahlfenster am Mauszeiger, dort wählt man das Zielformat, das Ergebnis landet neben dem Original. Alles läuft lokal mit FFmpeg, nichts wird hochgeladen.

- Aktive Quelle: dieses Repo, `LegendeSamuel/ClickConvert-OpenSource` (öffentlich, GPL-3.0-or-later, Releases nur als Quellcode).
- Ältere Entwicklungshistorie (Ring-Konzept bis 0.3.1-Pilot): ein privates Vorgänger-Repo, archiviert (nur lesbar); die Doku hier fasst sie zusammen.
- Stand: Version 0.3.1, Meilensteine 1–3 fertig. Offen ist Meilenstein 4 (siehe [Projektverlauf](docs/PROJEKTVERLAUF.md#offen)).

## Aufbau in Kürze

```
app/menu/          Rust-COM-DLL: IExplorerCommand „Konvertieren…“ (läuft in dllhost)
app/src-tauri/     Tauri-v2-App (Tray, Auswahlfenster, Konvertierung)
  src/ipc.rs       Named Pipe, nimmt die Auswahl der DLL an (Vertrauensgrenze, validiert)
  src/picker.rs    vorgewärmtes Fenster am Cursor, Einstellungsfenster
  src/kinds.rs     Dateityp-Erkennung, ohne Abhängigkeiten (auch von der DLL eingebunden)
  src/formats.rs   was eine Auswahl werden kann (Gruppen, Favoriten, Presets)
  src/jobs.rs      Warteschlange, ffmpeg, Abbrechen, Watchdog, atomares Speichern, Log
  src/config.rs    settings.json / presets.json in %LOCALAPPDATA%\ClickConvert
  src/pdf.rs       eigener JPEG→PDF-Schreiber (eine oder mehrere Seiten)
app/index.html, app/src/main.js       Auswahlfenster (S02–S04)
app/settings.html, app/src/settings.js Einstellungsfenster (S09/S10)
app/package/       MSIX-Manifest, build-msix.ps1, install.ps1, uninstall.ps1
replica/design/    Design-System: Tokens, Komponenten-CSS, picker.js (+ Test)
replica/features.csv  Feature-Matrix mit Stand je Feature
spike/win11-menu/  der Machbarkeits-Spike fürs Win11-Menü (Beleg, nicht produktiv)
```

Ausführlich: [Architektur](docs/architektur/ARCHITEKTUR.md).

## Befehle

Bauen, testen, Paket bauen und installieren: [Runbook](docs/runbooks/BAUEN_TESTEN_INSTALLIEREN.md). Kurz:

```powershell
npm --prefix app ci; npm --prefix app run build
$env:CARGO_TARGET_DIR = Join-Path $env:LOCALAPPDATA 'ClickConvert\cargo-targets\app'
cargo test --manifest-path app\src-tauri\Cargo.toml
powershell -NoProfile -ExecutionPolicy Bypass -File app\package\build-msix.ps1   # ohne Admin
powershell -NoProfile -ExecutionPolicy Bypass -File app\package\install.ps1     # als Administrator
```

## Regeln, die man kennen muss

- **Cargo-Ausgabe nie ins Repo oder in OneDrive** (`CARGO_TARGET_DIR` wie oben, das Build-Skript macht es selbst).
- **Unsigniertes MSIX = Admin-Installation.** Windows erlaubt unsignierte Pakete mit EXE/DLL nur für alle Benutzer. Nach Code-Änderungen die Version in `app/package/AppxManifest.xml` erhöhen, sonst lässt sich das Paket nicht drüberinstallieren.
- **FFmpeg nicht weitergeben.** Das Build-Skript kopiert das `ffmpeg.exe` aus dem `PATH` ins Paket; dessen Lizenz (meist GPL) gilt dann für das Paket. Siehe `THIRD_PARTY_NOTICES.md`.
- **Pipe ist eine Vertrauensgrenze:** nur Version 1, 1–10 000 absolute, existierende Pfade, keine unbekannten Felder (`ipc.rs`, getestet).
- **Kein WebView-Fenster im Haupt-Thread bauen** (Tray-Handler, synchroner Command): Windows friert ein („Application Hang“). Fenster auf einem Hintergrund-Thread bauen (`picker::show_settings`).
- **Die DLL bindet nur `kinds.rs` ein.** Alles andere hängt an Tauri und darf nicht in die DLL.
- **`CANCEL` in `jobs.rs` ist prozessweit:** Tests, die ffmpeg starten, laufen hinter `serial()`.
- **Dateinamen und Preset-Namen sind fremde Daten:** im Frontend nur per `textContent`, nie `innerHTML`.
- **Nie eine Datei überschreiben:** Ergebnisse gehen über eine Temp-Datei und `move_no_replace` auf einen freien Namen (`name (1).ext`).

Bekannte Fallen mit Lösung: [Fehlerbehebung](docs/runbooks/FEHLERBEHEBUNG.md). Warum etwas so ist: [Entscheidungen](docs/entscheidungen/INDEX.md).
