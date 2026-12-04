# Fehlerbehebung und Sackgassen

Stand: 04.12.2026
Alles, was beim Bau von ClickConvert schiefging, mit Ursache und Lösung, damit es nicht noch einmal passiert.

## Installation und Menü

| Symptom | Ursache | Lösung |
|---|---|---|
| „Konvertieren…“ fehlt bei einer Datei | `GetState` blendet den Eintrag bei unbekannten Formaten aus (gewollt) | mit Bild/Video/Audio/ZIP testen; neue Formate in `kinds.rs` eintragen |
| Eintrag fehlt auch bei Bildern | Windows 11 „Menü anpassen“ schaltet Einträge pro Paket; ein neues Paket (anderer Name) ist dort aus | in „Menü anpassen“ ClickConvert einschalten |
| `0x80073D2B` „unsigniertes Paket darf keine ausführbaren Aktivierungen enthalten“ | unsigniertes Paket mit EXE/DLL als normaler Benutzer | Admin-PowerShell (`install.ps1`); für Benutzer-Installation braucht es ein Zertifikat |
| Sparse Package wird abgelehnt | unsigniert geht nur ein vollständiges Paket | vollständiges MSIX bauen (so ist es heute) |
| `0x80070003` beim Installieren | das `.msix` lag unter `%LOCALAPPDATA%\<app>`; der Bereitstellungsdienst fand es dort nicht | `.msix` aus `%TEMP%` installieren (Build-Skript macht das) |
| Installation schlägt fehl, Paket schon da | gleiche Versionsnummer | `Identity Version` im Manifest erhöhen |
| Install-Skript öffnet endlos neue PowerShell-Fenster | Admin-Prüfung über den Gruppennamen „Administrators“; auf deutschem Windows heißt sie „Administratoren“ | Prüfung über `WindowsBuiltInRole::Administrator` (sprachunabhängig) |
| Doppelter Eintrag „Konvertieren…“ | Spike-Paket oder altes `RingConvert`-Paket noch installiert | `install.ps1` entfernt beide; sonst `Get-AppxPackage *RingConvert* \| Remove-AppxPackage -AllUsers` |

## Auswahlfenster

| Symptom | Ursache | Lösung |
|---|---|---|
| Einstellungen: weißes Fenster, dann „Absturz“ (Ereignisanzeige: Application Hang) | WebView-Fenster im Haupt-Thread gebaut (Tray-Handler/sync-Command) → Ereignisschleife blockiert | Fenster auf einem Hintergrund-Thread bauen (`picker::show_settings`) |
| Picker blitzt auf und verschwindet | Windows verweigert den Vordergrund; „Fokus verloren → schließen“ feuert sofort. Ein verstecktes WebView meldet `hasFocus()` noch als wahr | nur nach echtem `focus`-Ereignis schließen; beim Öffnen `hadFocus = false` |
| Picker an falscher Stelle (bei 125 % Skalierung) | `dllhost` ist nicht DPI-bewusst, `GetCursorPos` liefert skalierte Werte | `GetPhysicalCursorPos` in der DLL |
| Suchfilter blendet nichts aus | `display: grid` der Kacheln schlägt das `hidden`-Attribut | globale Regel `[hidden] { display: none !important }` |
| Lupe im Glas-Suchfeld unsichtbar | das Feld mit `backdrop-filter` ist ein eigener Stapelkontext und deckt das Symbol | `z-index: 1` am Symbol |
| Doppelte Anführungszeichen im Leer-Zustand | `<q>` setzt deutsche Anführungszeichen selbst | keine eigenen dazuschreiben |
| Farbflecken liegen über der Abdunklung | `z-index: -1` an Pseudo-Elementen malt über den Hintergrund des Elternelements | Licht in `::before`, Abdunklung in `::after` |

## Konvertierung

| Symptom | Ursache | Lösung |
|---|---|---|
| PNG → ICO verliert Transparenz | ffmpeg schreibt ein 32-Bit-BMP-Icon, das sich als `bgr0` (ohne Alpha) zurückliest | PNG im ICO-Container (`-c:v png -pix_fmt rgba`), Test `ico_keeps_transparency` |
| Abbrechen startet eine Neukodierung | nach dem abgebrochenen Stream-Copy lief der nächste Versuch | in der Versuchsschleife bei `CANCEL` sofort aufhören |
| „JPG, 50 %“ auf eine JPG passiert nichts | gleiches Format wurde immer übersprungen | nur ohne Optionen überspringen, sonst `name (1).jpg` |
| ffmpeg hängt ewig | kaputte Eingaben oder Netzlaufwerke | Watchdog: 60 s ohne Ausgabe → beenden |
| Ergebnis überschreibt eine gerade entstandene Datei gleichen Namens | `rename` ersetzt das Ziel | `move_no_replace` (`MoveFileW` ohne Ersetzen) mit erneutem Versuch auf den nächsten freien Namen |
| Log-Ordner im Explorer leer | Paket-Apps schreiben AppData umgeleitet nach `Packages\…\LocalCache` | `FileSystemWriteVirtualization disabled` im Manifest |

## Bauen und Testen

| Symptom | Ursache | Lösung |
|---|---|---|
| Menü-DLL baut nicht mehr | sie band `formats.rs` ein, das inzwischen an `config.rs`/Tauri hängt | Typ-Erkennung in `kinds.rs` ohne Abhängigkeiten auslagern |
| Tests schlagen zufällig fehl | `CANCEL` ist prozessweit, der Abbruch-Test stört parallele ffmpeg-Tests | ffmpeg-Tests hinter `serial()` |
| OneDrive synchronisiert Gigabytes / Dateisperren | Cargo-Ausgabe im Projektordner | `CARGO_TARGET_DIR` außerhalb (siehe Runbook) |
| `WriteFile` nicht gefunden (windows-Crate) | Funktion braucht das Feature `Win32_System_IO` | Feature in `Cargo.toml` ergänzen |
| Test-Skript schickt mehrere Pfade, Pipe lehnt ab | `powershell -File … -Paths a,b` übergibt einen einzigen Komma-String; die Pipe-Prüfung weist ihn korrekt ab | Pfade im Skript wieder aufteilen |
| Test sendet Tasten an ein fremdes Fenster | der Picker war nicht im Vordergrund; `$array -notmatch` liefert Elemente statt eines Wahrheitswerts | Tasten nur senden, wenn `foreground=True`; vorher `-join` |
| CSV-Feature-Matrix zerfällt in Spalten | Kommas in Notizen | Semikolons in Notizen |

## Aus der Ring-Phase (historisch)

| Symptom | Ursache | Lösung damals |
|---|---|---|
| Ring erschien nie | WebView2 nimmt in versteckt erstellten Fenstern keine Drops an | eigenes natives Fenster als Drop-Fänger |
| Datei wurde beim Ziehen verschoben | Shift beim Ziehen = „Verschieben“ im Explorer | Drop meldet immer „Kopieren“; mit dem Rechtsklick-Konzept erledigt |
| Zwei Ringe übereinander | zwei Instanzen, zwei Hooks | benannter Mutex, nur eine Instanz (heute noch in `main.rs`) |
| Kein echtes Glas hinter dem Ring | Acrylic/Mica nur bei aktiven Fenstern, Blur ignoriert runde Regionen | CSS-Tönung statt OS-Glas |
