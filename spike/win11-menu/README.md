# Spike: Eintrag im Windows-11-Hauptmenü

Frage: Kommt ein eigener Eintrag „Konvertieren…“ ins **neue** Win11-Kontextmenü (nicht unter „Weitere Optionen“),
ohne Code-Signing-Zertifikat?

## Aufbau

- `src/lib.rs`: COM-DLL in Rust (`windows` 0.62) mit einem `IExplorerCommand`. Invoke schreibt die ausgewählten
  Pfade nach `%LOCALAPPDATA%\RingConvertSpike\invoke.log` und öffnet das Log in Notepad.
- `src/host.rs`: leere EXE, weil das Manifest eine `<Application>` verlangt.
- `package/AppxManifest.xml`: vollständiges MSIX (`packagedClassicApp`) mit `windows.fileExplorerContextMenus`
  (Type `*`) und `windows.comServer` (SurrogateServer, also dllhost statt Explorer-Prozess).
- `install.ps1` / `uninstall.ps1`: bauen, packen (makeappx) und registrieren `-AllowUnsigned`.

## Ergebnis: Ja, mit einmaliger Admin-Installation, ohne Zertifikat

Prüfen ohne Explorer: `verify.exe <datei>...` (Build: `cargo build --release --bin verify`).

## Versuche (Windows 11 26H2, Build 26300)

| Versuch | Ergebnis |
| --- | --- |
| Sparse Package + `-ExternalLocation` + `-AllowUnsigned` | abgelehnt: 0x80073D2B „unsigniertes Paket darf keine ausführbaren Aktivierungen enthalten“ |
| Vollständiges MSIX, unsigniert, als normaler Benutzer | gleicher Fehler 0x80073D2B |
| Extensions auf Paketebene, ohne `<Application>` | ungültig: Das Menü-Extension muss unter `<Application>` stehen |
| .msix unter `%LOCALAPPDATA%\RingConvertSpike\` | 0x80070003 (Pfad nicht gefunden) im Deployment-Dienst, unter `%TEMP%` geht es. Ursache unklar |
| Vollständiges MSIX, unsigniert, **als Admin** | **funktioniert**: Paket Status Ok, „Konvertieren…“ im Win11-Hauptmenü, Klick aus Explorer kommt an (Log: `Desktop\battery.html`) |
| `verify.exe` (CoCreateInstance wie Explorer, 2 Dateien) | Titel „Konvertieren…“, Invoke ok, beide Pfade in einem Aufruf, DLL läuft in `DllHost.exe` |

Nebenbefund: Die DLL läuft mit Package-Identity, deshalb landen Schreibzugriffe nach `%LOCALAPPDATA%` umgeleitet in
`%LOCALAPPDATA%\Packages\RingConvert.MenuSpike_a03qcd2xbk57w\LocalCache\Local\RingConvertSpike\invoke.log`.
Fürs Produkt egal, weil die DLL dort nur die App-EXE mit den Pfaden startet. Die App braucht dann aber einen festen
Ort für Settings, der nicht vom Paket abhängt (oder die DLL liest nichts selbst).

Laut Microsoft ([Unsigned packages](https://learn.microsoft.com/windows/msix/package/unsigned-package)) gilt:
Ein unsigniertes Paket **mit ausführbarem Inhalt muss für alle Benutzer installiert werden, und das braucht
Admin-Rechte**. Nur Pakete ohne ausführbaren Inhalt gehen ohne Admin. Deshalb verlangt ConvertIt eine
Admin-PowerShell.

## Folgen für das Produkt

- Eigennutzung: einmal als Admin installieren, ohne Zertifikat und ohne Developer Mode. Updates brauchen erneut Admin.
- Verkauf: ein Code-Signing-Zertifikat (oder Store bzw. Azure Trusted Signing) ist nötig, dann geht die Installation
  per Benutzer ohne Admin.
- Ohne Admin und ohne Zertifikat ist nur der klassische Registry-Eintrag möglich (unter „Weitere Optionen“).

## Ausführen

Admin-PowerShell öffnen:

    cd <repo>\spike\win11-menu
    powershell -NoProfile -ExecutionPolicy Bypass -File .\install.ps1

Prüfen: Rechtsklick auf eine Datei, dann sollte „Konvertieren…“ oben im neuen Menü stehen. Nach dem Klick zeigt Notepad die Pfade.
Entfernen (Admin): `.\uninstall.ps1`
