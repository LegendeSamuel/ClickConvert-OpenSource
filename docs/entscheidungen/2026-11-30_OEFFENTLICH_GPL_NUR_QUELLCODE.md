# Öffentliches Repo unter GPL, Releases nur als Quellcode

Stand: 04.12.2026
Warum es ein neues öffentliches Repo gibt und warum kein Installationspaket veröffentlicht wird.

**Kontext.** Entwickelt wurde in einem privaten Repo mit interner Historie (Ring-Phase, Recherche-Notizen, persönliche lokale Konfiguration). Das gebaute MSIX bündelt das `ffmpeg.exe` vom Build-Rechner; beim 0.3.1-Pilot war das ein GPL-Build mit libx264. Das Paket ist außerdem unsigniert.

**Entscheidung (30.11.2026).**
- Lizenz **GPL-3.0-or-later**.
- Neues öffentliches Repo `LegendeSamuel/ClickConvert-OpenSource` mit eigenem, bereinigtem Initial-Commit (ohne interne Historie, persönliche Konfiguration und Recherche-Material); Commit-Autor mit GitHub-Noreply-Adresse.
- Release `v0.3.1` **nur als Quellcode**, kein MSIX angehängt. Wer testen will, baut das Paket selbst (README).
- Das private Vorgänger-Repo ist archiviert (nur lesbar).

**Folgen.**
- Weiterentwicklung findet nur noch im öffentlichen Repo statt; dort liegt auch diese Dokumentation.
- Vor einer Weitergabe eines Pakets: FFmpeg-Build festlegen, dessen Lizenzhinweise und Quellen bereitstellen (`THIRD_PARTY_NOTICES.md`) und signieren.
- Öffentliche Doku nennt keine persönlichen Pfade, Konten oder Rechnernamen.
