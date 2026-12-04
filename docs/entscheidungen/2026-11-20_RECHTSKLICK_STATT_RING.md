# Rechtsklick-Menü statt Drag-Ring

Stand: 04.12.2026
Warum aus „RingConvert“ (Datei ziehen + Shift → Ring am Cursor) ein Eintrag im Explorer-Kontextmenü mit Auswahlfenster wurde.

**Kontext.** Der Ring brauchte einen globalen Low-Level-Maus- und Tastatur-Hook, eine Drag-Geste mit gedrückter Taste und ein eigenes natives Fenster, das den Drop abfängt, weil WebView2 in versteckt erstellten Fenstern keine Drops annimmt. Shift beim Ziehen bedeutet im Explorer zudem „Verschieben“. Viele bewegliche Teile, jedes kann brechen; der manuelle Test im echten Explorer stand noch aus. Ein vergleichbares Tool zeigte: Rechtsklick → kleines Fenster → auswählen ist einfacher.

**Entscheidung.**
- Ein einziger Eintrag „Konvertieren…“ im **neuen** Windows-11-Menü (nicht unter „Weitere Optionen anzeigen“).
- Er öffnet ein **Fenster** statt eines Untermenüs: Platz für Gruppen, Suche, Optionen und Fortschritt; lange Untermenüs sind der häufigste Kritikpunkt an vergleichbaren Tools.
- Das Fenster öffnet am Mauszeiger, Tastatur komplett (tippen filtert, Pfeiltasten, Enter, Esc).

**Folgen.**
- Kein globaler Hook, kein Drop-Fang, keine Tastenkombination mehr; der Ring-Code wurde gelöscht.
- Neue Abhängigkeit: der Eintrag im neuen Menü braucht eine Paket-Identität (siehe [MSIX](2026-11-20_MSIX_UNSIGNIERT_ADMIN.md)).
- Der Eintrag erscheint nur bei Formaten, die ClickConvert kennt.
