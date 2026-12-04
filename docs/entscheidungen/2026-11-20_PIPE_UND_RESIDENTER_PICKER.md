# Named Pipe und residenter Picker

Stand: 04.12.2026
Warum die Menü-DLL nur weiterreicht und die App dauerhaft im Tray läuft.

**Kontext.** Die DLL läuft in einem fremden Prozess (`dllhost`) mit eingeschränktem Kontext. Ein WebView2-Fenster braucht bei einem Kaltstart spürbar Zeit. Explorer liefert die ganze Auswahl auf einmal (`IShellItemArray`), auch bei hunderten Dateien. Im Paket werden Schreibzugriffe auf AppData umgeleitet, eine Named Pipe dagegen nicht.

**Entscheidung.**
- Die DLL konvertiert nichts: sie schickt Pfade und physische Cursorposition als eine JSON-Nachricht an `\\.\pipe\ClickConvert-<Sitzung>` und erlaubt der App per `AllowSetForegroundWindow`, nach vorn zu kommen. Läuft die App nicht, startet die DLL sie aus dem Paketordner.
- Die App bleibt im Tray (Autostart über das Paket) und hält das Auswahlfenster versteckt bereit; es wird nur befüllt, positioniert und gezeigt.
- Die Pipe gilt als Vertrauensgrenze: Version, Anzahl, absolute vorhandene Pfade, keine fremden Felder, Größenlimit, keine Remote-Clients.

**Folgen.**
- Das Fenster ist sofort da, wenn die App läuft; nur der erste Start nach der Anmeldung kostet etwas.
- Keine Längengrenze einer Kommandozeile bei großen Auswahlen.
- Die DLL ändert sich selten; Explorer bleibt stabil.
- Fallstricke: Verweigert Windows den Vordergrund, darf das Fenster nicht bei Fokusverlust schließen ([Fehlerbehebung](../runbooks/FEHLERBEHEBUNG.md)).
