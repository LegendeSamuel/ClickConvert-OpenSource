# Architektur

Stand: 04.12.2026
Wie ClickConvert aufgebaut ist: Bausteine, Datenfluss, Schnittstellen, gespeicherte Dateien, Paket, Design-System und Tests (Version 0.3.1).

## Überblick

Lokale Windows-App ohne Server, ohne Konto, ohne Upload, ohne Datenbank. Drei Teile in **einem** MSIX-Paket:

| Teil | Technik | Aufgabe |
|---|---|---|
| `clickconvert_menu.dll` | Rust, `windows`-Crate 0.62, COM | Eintrag „Konvertieren…“ im Win11-Kontextmenü (`IExplorerCommand`) |
| `clickconvert.exe` | Tauri v2 (Rust + WebView2), Vite, reines DOM/CSS | Tray-App, Auswahlfenster, Einstellungen, Konvertierung |
| `ffmpeg.exe` | aus dem `PATH` des Build-Rechners kopiert | Bild, Video, Audio |

## Datenfluss

```
Explorer ─Rechtsklick─▶ clickconvert_menu.dll  (läuft in dllhost, mit Paket-Identität)
                          GetState: nur sichtbar, wenn eine Datei ein bekanntes Format hat (kinds.rs)
                          Invoke:   Pfade + physische Cursorposition als JSON
                            ├─ Pipe vorhanden ─▶ AllowSetForegroundWindow(App) ─▶ schreiben
                            └─ sonst: clickconvert.exe aus dem Paketordner starten, bis 4 s auf die Pipe warten
                                              │
clickconvert.exe (Tray, resident) ◀───────────┘
  ipc.rs     Pipe-Server, prüft jede Nachricht
  picker.rs  Auswahl merken, choices berechnen, Fenster an den Cursor, anzeigen, fokussieren
  WebView    picker://open ─▶ Kacheln; Klick/Enter ─▶ convert ─▶ job://start|row|done ─▶ Fortschritt
  jobs.rs    eine Warteschlange, ffmpeg mit Watchdog, Temp-Datei ─▶ freier Name, Log, Toast
```

Warum die DLL nur weiterreicht: Sie läuft fremd im `dllhost`, soll nie hängen und selten neu gebaut werden. Sie liest keine Einstellungen und konvertiert nichts.

## Schnittstellen

### Named Pipe (DLL → App)

- Name: `\\.\pipe\ClickConvert-<Sitzungs-ID>` (gleiche Formel in `ipc.rs` und `menu/src/lib.rs`; eine Pipe pro angemeldeter Windows-Sitzung).
- Eine JSON-Nachricht pro Verbindung: `{"v":1,"paths":["C:\\…"],"cursor":[x,y]}`.
- Prüfung (`ipc::parse`, getestet): `v == 1`, 1 bis 10 000 Pfade, jeder absolut und vorhanden, keine unbekannten Felder, höchstens 4 MiB. `PIPE_REJECT_REMOTE_CLIENTS`.
- Der Cursor kommt in **physischen** Pixeln (`GetPhysicalCursorPos`), weil `dllhost` nicht DPI-bewusst ist.

### Tauri-Commands und Events (UI ↔ Rust)

| Kanal | Richtung | Inhalt |
|---|---|---|
| `picker://open` | Rust → UI | `Choices`: Titel, Formate, Gruppen mit Kacheln, Favoriten, Animation an/aus, Dateiendungen |
| `convert(choice, params?)` | UI → Rust | Ziel-ID (`JPG`, `ZIP`, `MergePDF`, `preset:<id>`) und optional Qualität/Größe |
| `job://start` / `job://row` / `job://done` | Rust → UI | Zeilen, je Zeile Zustand (`running`, `done`, `skipped`, `failed`, `cancelled`) und Fortschritt, am Ende Ergebnisse |
| `job_cancel`, `log_open`, `reveal(path)` | UI → Rust | Abbrechen, Log-Ordner öffnen, Ergebnis im Explorer markieren |
| `picker_hide`, `picker_fit(height)`, `settings_open` | UI → Rust | Fenster steuern |
| `settings_get`, `favorite_toggle`, `animations_set`, `recent_clear`, `presets_list`, `preset_save`, `preset_delete` | UI → Rust | Einstellungen und Presets (in `config.rs` geprüft) |

## Bausteine im Detail

**`kinds.rs`** – Dateiendung → Art (Bild, Video, Audio, ZIP, Sonstiges) und Anzeigename. Keine Abhängigkeiten, weil die DLL die Datei per `#[path]` mitkompiliert.

**`formats.rs`** – `choices(paths, settings, presets)`: Gruppen in dieser Reihenfolge: Favoriten (sonst feste Vorschläge „Häufig“), Zuletzt (max. 4), Presets (nur wenn ihre Eingabe-Endungen zu **allen** Dateien passen), dann Bild/Video/Audio/Dokument/Werkzeuge. Bei gemischter Auswahl die Vereinigung aller Ziele; `accepts(kind, target)` entscheidet später pro Datei. „Eine PDF“ (`MergePDF`) nur bei mehreren Bildern. Jedes angebotene Ziel wird in `jobs::tests::every_offered_target_converts` wirklich konvertiert.

**`picker.rs`** – Das Fenster `picker` wird beim Start versteckt angelegt (schnell da). `open` setzt es neben den Cursor (`place`: 8 px Abstand, an Bildschirmkante umgeklappt, Arbeitsbereich des Monitors per `MonitorFromPoint`). `show_settings` baut das Einstellungsfenster **auf einem Hintergrund-Thread** (sonst friert Windows ein).

**`jobs.rs`**
- Eine globale Warteschlange (`QUEUE`), ein Job nach dem anderen.
- Pro Datei: passt das Ziel nicht (gemischte Auswahl) → übersprungen; gleiches Format ohne Optionen → übersprungen; sonst konvertieren. Fehler einer Datei stoppen die anderen nicht.
- Video: zuerst Stream-Copy (Container wechseln ohne Neukodierung), sonst neu kodieren. Mit Optionen immer neu kodieren. Ein abgebrochener Stream-Copy fällt nicht in die Neukodierung.
- Optionen: Qualität 1–100 wird auf den Regler des Encoders abgebildet (`-q:v`, `-quality`, `-crf`, `-q:a`), Größe als `scale`-Filter vor bestehenden Filtern (gerade Maße für yuv420).
- Abbrechen und Watchdog: ein Wächter-Thread beendet ffmpeg bei `CANCEL` oder nach 60 s ohne Ausgabe.
- Speichern: in eine Temp-Datei im Zielordner, dann `move_no_replace` (`MoveFileW` ohne Ersetzen) auf `name.ext`, `name (1).ext` … Das Original wird nie angefasst, eine fremde Datei nie überschrieben.
- Fehlertexte: `friendly()` macht aus ffmpeg-Ausgaben deutsche Sätze, die ffmpeg-Zeile steht in Klammern dahinter. Fehler landen in `logs\clickconvert.log`.
- Bild → PDF und Bilder → eine PDF: ffmpeg macht JPEGs (weiß hinter Transparenz), `pdf.rs` baut die PDF ohne Bibliothek (`/DCTDecode`, eine Seite pro Bild, 96 dpi).
- ICO: PNG im ICO-Container, damit Alpha erhalten bleibt.

**`config.rs`** – Dateien in `%LOCALAPPDATA%\ClickConvert`, bei jedem Zugriff gelesen (klein). Kaputte Datei → `.json.bak` und Standardwerte, nie ein Absturz. Schreiben atomar über `.json.tmp`.

## Gespeicherte Dateien

| Datei | Inhalt |
|---|---|
| `settings.json` | `version`, `favorites` (max. 12), `recent` (max. 8), `animations` |
| `presets.json` | `version`, `presets[]` mit `id`, `name` (1–60 Zeichen), `target`, `params` (`quality` 1–100, `scalePct` 1–400), `inputExts`, `order` (max. 200 Presets) |
| `logs\clickconvert.log` | `[Zeit] datei -> ziel: Fehler` |

Das Manifest schaltet die Schreib-Virtualisierung ab (`FileSystemWriteVirtualization disabled`), damit diese Dateien im echten `%LOCALAPPDATA%` liegen und der Explorer den Log-Ordner findet.

## Paket (`app/package/AppxManifest.xml`)

- Vollständiges MSIX, `uap10:RuntimeBehavior="packagedClassicApp"`, Publisher mit OID → installierbar mit `Add-AppxPackage -AllowUnsigned` (Admin).
- `windows.fileExplorerContextMenus` mit `ItemType Type="*"` + `windows.comServer` als `SurrogateServer` (DLL läuft in `dllhost`, nicht im Explorer).
- `windows.startupTask`: die Tray-App startet mit der Anmeldung.
- Inhalt: `clickconvert.exe`, `clickconvert_menu.dll`, `ffmpeg.exe`, drei Logos.

## Design-System (`replica/design/`)

- `tokens.json` / `tokens.css`: Farben hell und dunkel über `light-dark()`, Fluent-Proportionen (32-px-Controls, 4-px-Raster, Segoe UI Variable). Kontrast mit einem WCAG-Prüfskript geprüft (39 Paare, 0 AA-Fehler, inklusive Worst Case „hellste Aurora-Stelle hinter Glas“).
- `components.css`: Kacheln, Suchfeld, Buttons, Fortschrittsbalken (natives `<progress>`), Dialog, Aurora-Look `.picker--aurora` mit `.aurora`-Ebene (bewegt sich nur bei `prefers-reduced-motion: no-preference` und eingeschalteter Animation).
- `picker.js`: Tippen filtert, Pfeiltasten springen räumlich zwischen Kacheln (Kantenabstand, Überlappung zuerst), Fokus bleibt im Suchfeld (Combobox + `aria-activedescendant`). Test: `picker.test.mjs`.

## Tests

| Befehl | Prüft |
|---|---|
| `cargo test` in `app/src-tauri` (31 Tests) | jede angebotene Konvertierung echt mit ffmpeg, Transparenz in JPG/ICO, Abbrechen < 3 s ohne Temp-Datei, Optionen, Mehrseiten-PDF, deutsche Fehler, Pipe-Prüfung, Fensterposition, Einstellungen/Presets, `move_no_replace` |
| `cargo test` in `app/menu` | DLL baut |
| `node replica/design/picker.test.mjs` | räumliche Pfeiltasten und Filter |
| manuell nach Installation | Menü im Explorer, Mehrfachauswahl, Einstellungen (siehe Runbook) |
