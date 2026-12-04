# Vollständiges unsigniertes MSIX mit Admin-Installation

Stand: 04.12.2026
Wie der Eintrag ins neue Windows-11-Kontextmenü kommt, ohne Code-Signing-Zertifikat.

**Kontext.** Ins neue Win11-Menü kommen nur Erweiterungen mit Paket-Identität (`IExplorerCommand`, registriert über ein MSIX). Klassische Registry-Einträge landen nur unter „Weitere Optionen anzeigen“. Ein Zertifikat gab es nicht. Der Spike (`spike/win11-menu/README.md`) hat die Wege durchprobiert:

| Versuch | Ergebnis |
|---|---|
| Sparse Package + externe DLL, unsigniert | abgelehnt (0x80073D2B, „keine ausführbaren Aktivierungen“) |
| Vollständiges MSIX, unsigniert, als normaler Benutzer | gleicher Fehler |
| Extensions ohne `<Application>` | ungültig, das Menü-Extension braucht eine Application |
| Vollständiges MSIX, unsigniert, als Admin | **funktioniert** |

Laut Microsoft müssen unsignierte Pakete mit ausführbarem Inhalt für alle Benutzer installiert werden, also mit Admin-Rechten.

**Entscheidung.** Ein vollständiges MSIX (App, DLL, ffmpeg), Publisher mit OID, installiert mit `Add-AppxPackage -AllowUnsigned` aus einer Admin-PowerShell (`app/package/install.ps1`).

**Folgen.**
- Jede Installation und jedes Update braucht Admin; vor jedem Neubau die Paketversion erhöhen.
- Eine Weitergabe an andere bräuchte ein Code-Signing-Zertifikat; dann ginge die Installation pro Benutzer ohne Admin.
- Ohne Zertifikat und ohne Admin bliebe nur der klassische Registry-Eintrag; der wurde nicht gebaut.
