# Projektverlauf

Stand: 04.12.2026
Wie ClickConvert vom Ring-Konzept zur öffentlichen 0.3.1 kam: was wann gebaut wurde, warum, und was offen ist.

## Kurzfassung

| Datum | Ergebnis |
|---|---|
| 20.10.2026 | Erste App „RingConvert“: Datei ziehen, Shift halten, Ring am Cursor, Format wählen |
| 20.11.2026 | Kurswechsel zum Explorer-Kontextmenü; Recherche, Spike, Architektur, Design |
| 20.11.2026 | Meilenstein 1 (vertikaler Schnitt), Umbenennung in **ClickConvert**, Meilensteine 2 und 3 |
| 30.11.2026 | 0.3.1: Explorer-Pilot bestanden, Release, öffentliches Repo (GPL, nur Quellcode) |
| 04.12.2026 | Diese Dokumentation |

## Phase 0 – Ring-Konzept (Oktober 2026)

**Idee:** Eine Datei aus dem Explorer ziehen und dabei Shift halten; am Cursor erscheint ein runder Ring mit Zielformaten, man lässt die Datei auf dem gewünschten Format los. Vorbild war ein macOS-Tool mit diesem Bedienkonzept.

**Gebaut:** Tauri-v2-App im Tray (Rust + WebView2), globaler Low-Level-Maus- und Tastatur-Hook, Ring als transparentes Fenster, Konvertierung mit FFmpeg. Danach Unterringe für Gruppen, ZIP für alles, Bild → PDF mit eigenem PDF-Schreiber, Video → Standbild.

**Was schwer war:**
- WebView2 nimmt in einem versteckt erstellten Fenster keine Drops an, und Tauris eigenes Drag-and-drop greift dort nicht. Lösung damals: ein eigenes natives Fenster, das den Drop abfängt.
- Shift beim Ziehen bedeutet im Explorer „Verschieben“; lässt man außerhalb des Rings los, wird die Datei verschoben.
- Acrylic/Mica zeichnet nur bei aktiven Fenstern, Blur ignoriert runde Fensterregionen; der Ring bekam deshalb eine CSS-Tönung statt echtem Glas.
- Zwei Instanzen erzeugten zwei Hooks und zwei Ringe; Lösung: benannter Mutex (lebt bis heute in `main.rs`).

Der Ring hat funktioniert, aber er hing an einem globalen Hook, an einer Drag-Geste mit Tastenkombination und an einem Fenster, das Drops abfangen muss: viele bewegliche Teile, die jeweils brechen können.

## Kurswechsel – Rechtsklick statt Ring (20.11.2026)

Auslöser: Ein anderes Tool, das die Konvertierung einfach ins Rechtsklick-Menü hängt und dann ein kleines Fenster öffnet. Das braucht keinen Hook, keine Tastenkombination und keinen Drop. Begründung und Abwägung: [Entscheidung](entscheidungen/2026-11-20_RECHTSKLICK_STATT_RING.md).

**Recherche:** Öffentliche Open-Source-Projekte derselben Art, gelesen wurden nur README, Wiki und Issue-Titel, kein Code übernommen:
- FileConverter (Tichau): sehr verbreitet, Presets und Ausgabe-Templates, aber nicht im neuen Win11-Menü, kein Dark Mode, hängende ffmpeg-Prozesse und verlorene ICO-Transparenz sind häufige Beschwerden.
- ConvertIt: der einzige Kandidat im neuen Win11-Menü (unsigniertes MSIX, Admin-Installation).
- Converta (Frame-Picker), Convert-Z (Remux statt Neukodierung), Sorci3/File-converter.

Daraus die Lücke: Eintrag im **neuen** Menü, ein **Fenster** statt eines langen Untermenüs (Platz für Gruppen, Suche, Optionen, Fortschritt), robust gegen hängendes ffmpeg, Dark Mode.

**Spike (gleicher Tag):** Rust-COM-DLL mit `IExplorerCommand` im MSIX-Paket. Ergebnis: Funktioniert, aber nur als **vollständiges** unsigniertes Paket mit **Admin-Installation**; ein Sparse Package wird unsigniert abgelehnt. Mehrfachauswahl kommt als **ein** Aufruf an. Protokoll: [`spike/win11-menu/README.md`](../spike/win11-menu/README.md), Entscheidung: [MSIX](entscheidungen/2026-11-20_MSIX_UNSIGNIERT_ADMIN.md).

**Architektur:** Die DLL konvertiert nichts, sie reicht die Auswahl per Named Pipe an die Tray-App weiter; die App hält ein vorgewärmtes Fenster bereit, das am Cursor aufgeht. [Entscheidung](entscheidungen/2026-11-20_PIPE_UND_RESIDENTER_PICKER.md), Details: [Architektur](architektur/ARCHITEKTUR.md).

**Design:** Zuerst ein Windows-11-Fluent-Look (hell und dunkel über `light-dark()`, Kontrast geprüft). Auf Wunsch dann der heutige Look für das Auswahlfenster: tiefes Schwarz, treibende Regenbogen-Aurora, Kacheln aus dunklem Glas. [Entscheidung](entscheidungen/2026-11-20_AURORA_GLAS_LOOK.md).

## Meilenstein 1 – vertikaler Schnitt (20.11.2026)

Rechtsklick auf ein PNG → „Konvertieren…“ → Fenster am Cursor → JPG → Datei neben dem Original → Toast. Ring-Code (`hook.rs`, `dropcatcher.rs`, `portal.rs`) gelöscht.

Unterwegs gelöst:
- Bei 125 % Skalierung landete das Fenster falsch: `dllhost` ist nicht DPI-bewusst, `GetCursorPos` liefert dort skalierte Werte → `GetPhysicalCursorPos`.
- Das Menü fehlte bei einer HTML-Datei: gewollt, der Eintrag erscheint nur bei Formaten, die ClickConvert kennt.
- Das Windows-Update brachte „Menü anpassen“: Einträge lassen sich dort pro Paket ein- und ausschalten.

Danach **Umbenennung RingConvert → ClickConvert** (Produktname, Paket-Identität, Pipe- und Mutex-Namen, Binärnamen); das Installationsskript entfernt alte Pakete unter ihren alten Namen.

## Meilenstein 2 – Musts (20.11.2026)

- Fortschritt **pro Datei**; eine kaputte Datei stoppt die anderen nicht mehr.
- **Abbrechen** beendet ffmpeg in unter drei Sekunden und räumt die Teildatei weg.
- **Watchdog:** 60 Sekunden ohne ffmpeg-Ausgabe → Prozess beenden, klarer Fehler.
- **Fehlerprotokoll** in `%LOCALAPPDATA%\ClickConvert\logs`, Knopf „Log-Ordner öffnen“.
- **ICO behält Transparenz** – der neue Test fand genau den FileConverter-Fehler auch bei uns.
- Der Picker blitzte auf und verschwand, wenn Windows den Vordergrund verweigerte; „Fokus verloren → schließen“ greift jetzt nur nach echtem Fokus.

## Meilenstein 3 – Shoulds (20.11.2026)

- **Optionen** pro Konvertierung (Qualität, Größe) über das Regler-Symbol oder Alt+Enter.
- **Presets** aus den Optionen speichern; sie erscheinen nur, wenn sie zu allen gewählten Dateien passen.
- **Favoriten** und **Zuletzt** (in `settings.json`).
- **Gemischte Auswahl:** alle Ziele, unpassende Dateien werden pro Zeile übersprungen.
- **Mehrere Bilder → eine PDF**, benannt nach dem Ordner.
- **Deutsche Fehlertexte** statt der rohen ffmpeg-Zeile; „Im Ordner zeigen“.
- **Einstellungsfenster** (Tray oder Picker-Kopf): Presets, Favoriten, Zuletzt, Aurora an/aus, Log.

Danach meldete der Nutzer: Einstellungen öffnen → weißes Fenster → Absturz. Ursache war ein „Application Hang“, weil das Fenster im Haupt-Thread gebaut wurde; seitdem baut ein Hintergrund-Thread das Fenster ([Fehlerbehebung](runbooks/FEHLERBEHEBUNG.md)).

## 0.3.1 und Veröffentlichung (30.11.2026)

Fortgeführt mit GitHub Copilot:
- Code-Review; `save_atomically` nutzt jetzt `move_no_replace` (Windows `MoveFileW` ohne Ersetzen), damit eine gleichzeitig entstandene Datei gleichen Namens nie überschrieben wird. Testzahl: 31.
- Versionen auf 0.3.1 / MSIX 0.3.1.0; Admin-Installation und Explorer-Pilot bestanden (Menü sichtbar nach der Windows-Einstellung, Einzel- und Mehrfachauswahl, Einstellungen).
- Lizenz **GPL-3.0-or-later**, neues bereinigtes öffentliches Repo `ClickConvert-OpenSource` mit eigenem Initial-Commit; Release `v0.3.1` **nur als Quellcode**, kein MSIX (das Paket enthielte ein GPL-FFmpeg). Das private Repo wurde archiviert. [Entscheidung](entscheidungen/2026-11-30_OEFFENTLICH_GPL_NUR_QUELLCODE.md).

## Offen

Meilenstein 4 laut `replica/features.csv`:
- Frame-Picker für Standbilder aus Videos (heute: ffmpeg wählt per `thumbnail` ein Bild).
- PDF → Bilder (braucht eine PDF-Render-Engine).
- HEIC- und JPEG-XL-Eingang.
- Englische Oberfläche.
- Konflikt-Dialog „Ersetzen / Beide behalten / Überspringen“ (heute immer `name (1).ext`).
- Presets umbenennen und sortieren.
- Knopf „Im Ordner zeigen“ im Windows-Toast (das Notification-Plugin kann unter Windows keine Aktionen).
- Für eine Weitergabe: Code-Signing-Zertifikat (dann Installation pro Benutzer ohne Admin) und ein FFmpeg-Build mit geklärter Lizenz.
