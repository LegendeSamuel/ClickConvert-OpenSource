# Tauri v2, Rust und FFmpeg

Stand: 04.12.2026
Warum ClickConvert eine Tauri-App mit Rust-Kern und FFmpeg ist.

**Kontext.** Gesucht war ein lokales Windows-Werkzeug, das dauerhaft im Hintergrund bereitsteht, schnell ein kleines Fenster zeigt und Bilder, Videos und Audio konvertiert. Kein Konto, kein Server, kein Upload.

**Entscheidung.**
- **Tauri v2**: Rust-Kern plus WebView2-Oberfläche. Deutlich kleiner und sparsamer im Speicher als Electron, WebView2 ist in Windows 11 schon vorhanden. Win32-Zugriff über das offizielle `windows`-Crate.
- **Oberfläche ohne Framework**: ein Fenster mit Kacheln, Suche und Fortschritt; reines DOM/CSS mit Vite reicht.
- **FFmpeg als externe EXE** für alle Medien: Stream-Copy für schnellen, verlustfreien Containerwechsel, `-progress pipe:1` für echten Fortschritt. Für PDF ein eigener, kleiner JPEG-in-PDF-Schreiber statt einer Bibliothek.
- **Keine Datenbank**: zwei kleine JSON-Dateien reichen (`settings.json`, `presets.json`).

**Folgen.**
- Das Paket bündelt `ffmpeg.exe`; dessen Lizenz bestimmt, ob ein Paket weitergegeben werden darf (siehe [Öffentlich, GPL](2026-11-30_OEFFENTLICH_GPL_NUR_QUELLCODE.md)).
- Cargo-Builds erzeugen mehrere GB; die Ausgabe liegt außerhalb des Repos und außerhalb von OneDrive.
- Ein früher Plan, ImageMagick, 7-Zip und qpdf mitzuliefern, wurde nicht gebraucht: FFmpeg plus das `zip`-Crate decken alles Angebotene ab.
