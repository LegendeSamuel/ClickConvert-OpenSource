# Aurora- und Glas-Look für das Auswahlfenster

Stand: 04.12.2026
Warum das Auswahlfenster schwarz mit treibender Aurora und Glas-Kacheln ist und wie die Lesbarkeit gesichert ist.

**Kontext.** Das erste Design folgte Windows 11 (Fluent-Proportionen, hell und dunkel nach System, Kontrast geprüft). Gewünscht war dann ein eigenständigerer Look: tiefes Schwarz, eine Regenbogen-Aurora, die hin und her treibt, Karten aus Glas mit Blur, runden Ecken und helleren Kanten.

**Entscheidung.**
- Das **Auswahlfenster** nutzt `.picker--aurora`: Hintergrund `#050507`, Farbflecken in `oklch` (Verläufe bleiben satt), stark weichgezeichnet, darüber eine schwarze Abdunklung; Kacheln, Suchfeld und Buttons aus **dunklem** Glas (`backdrop-filter`) mit heller Kante.
- Das **Einstellungsfenster** bleibt im ruhigen Windows-Look (hell/dunkel nach System).
- Bewegung nur über `translate`/`rotate`/`scale` einer Ebene und nur bei `prefers-reduced-motion: no-preference`; zusätzlich in den Einstellungen abschaltbar (WCAG 2.2.2).

**Folgen und Lesbarkeit.**
- Kontrast wurde für den ungünstigsten Fall gerechnet: hellste Aurora-Stelle unter Abdunklung und Glas. Ergebnis 39 Paare, 0 AA-Fehler.
- Daraus Regeln: Text, der **direkt** auf der Aurora steht (Gruppen-Überschriften, Dateityp), ist weiß statt grau; auf der aktiven Kachel nimmt der Hinweistext die Textfarbe an.
- Die Kacheln sind bewusst dunkles statt helles Glas: so kann die Aurora kräftig leuchten, ohne den Text zu gefährden.
