# Task_14: Archiv-Sicherheit

> ## ⚠️ PFLICHT – BEVOR DU IRGENDETWAS ANDERES TUST
>
> 1. **Lies als Allererstes die Datei `AGENTS.md` im übergeordneten Ordner `Roadmap/`** (von hier: `../AGENTS.md`) und befolge sie strikt.
> 2. **Deine allererste Aktion** ist, diese Datei in `RUN_Task_14.md` umzubenennen, um den Task als laufend zu markieren. Das passiert **noch bevor irgendein Code geschrieben** wird.

## Ziel

Das Archiv bleibt verlässlich: Vor jedem Job wird geprüft, ob genug Speicherplatz frei ist; Dateien werden zuerst als Temp-Datei geschrieben und erst nach Erfolg umbenannt; für jede Datei wird eine Prüfsumme in einem Manifest festgehalten; bereits archivierte Episoden/Filme werden erkannt; jeder Job schreibt ein Protokoll.

## Kontext & Abhängigkeiten

- **Voraussetzung:** Task_13 archiviert.
- **Relevantes Vorwissen:** Warteschlange (Task_13), Pfade (Task_09), Export/Encode (Task_03/12).

## Umfang

**Gehört dazu:**

- Speicherplatzprüfung (Zielfestplatte und Arbeitsordner) anhand Remux-Größe bzw. Größenschätzung + Sicherheitsreserve; verständliche Meldung, Job wartet.
- Schreiben nach `<name>.part` und atomares Umbenennen nach Erfolg; Aufräumen verwaister `.part`-Dateien beim Start.
- Prüfsummen (z. B. BLAKE3 oder xxHash3, schnell bei großen Dateien) in einem Manifest pro Serie/Film (`.plattenbau/manifest.json`) mit Quelle, Profil, Datum.
- Archiv-Index: Erkennung bereits vorhandener Episoden/Filme (über Manifest/NFO-IDs) → Hinweis in der Zuordnungstabelle ("schon archiviert").
- Funktion "Archiv prüfen": Prüfsummen erneut berechnen und Abweichungen melden.
- Job-Protokoll (Text) mit FFmpeg-Befehl, Dauer, Warnungen; in der GUI einsehbar.

**Gehört nicht dazu:**

- Backups auf mehrere Platten, Cloud-Sync.

## Umsetzungsschritte

1. [ ] Speicherplatzabfrage (Windows `GetDiskFreeSpaceExW`) hinter Trait kapseln und testen.
2. [ ] Temp-Datei + Umbenennen in den Export-Pfad integrieren.
3. [ ] Prüfsummen-Berechnung (gestreamt) und Manifest implementieren.
4. [ ] Archiv-Index und Duplikaterkennung implementieren; in Task_08-Zuordnung als Hinweis einbinden (Startepisode nachfolgender Discs ableiten, siehe offene Frage in Task_08).
5. [ ] "Archiv prüfen" implementieren.
6. [ ] Job-Protokolle schreiben und in der GUI anzeigen.

## Tests

Alle Tests dieses Tasks werden permanent in `tests/` im Hauptverzeichnis des Projekts abgelegt (siehe `AGENTS.md`).

- Zu wenig Platz (gemockt) → Job startet nicht, Meldung erscheint.
- Abbruch mitten im Schreiben → keine fertige Zieldatei, nur `.part`, das beim Start aufgeräumt wird.
- Manifest enthält korrekte Prüfsumme; Manipulation einer Datei wird von "Archiv prüfen" erkannt.
- Duplikat: bereits archivierte Episode wird in der Zuordnung markiert.

## Akzeptanzkriterien

Der Task gilt erst als fertig, wenn alle Punkte erfüllt und durch Tests oder einen konkreten Befehl belegt sind:

- [ ] Kein Szenario hinterlässt eine halb geschriebene Datei unter dem endgültigen Namen (Tests).
- [ ] "Archiv prüfen" meldet eine absichtlich veränderte Datei (Test).
- [ ] Alle Tests grün.

## Offene Fragen / Annahmen

- Algorithmus der Prüfsumme (BLAKE3 vs. xxHash3) wird hier entschieden und in README notiert.

## Notizen zu diesem Task

Taskspezifische Informationen während der Arbeit hier festhalten. Taskübergreifendes gehört in `Roadmap/README.md`.

## Abschluss-Checkliste

Reihenfolge und Details stehen in `AGENTS.md`, Abschnitt "Abschluss- und Archivierungs-Workflow".

- [ ] Alle Akzeptanzkriterien erfüllt, Tests liegen permanent in `tests/` und laufen grün
- [ ] Abschnitt "Erkenntnisse für Folge-Agenten" unten ausgefüllt
- [ ] Folge-Tasks und `Roadmap/README.md` geprüft und bei Bedarf angepasst
- [ ] Datei ohne `RUN_` nach `Roadmap/Archiv/` verschoben

## Erkenntnisse für Folge-Agenten

<!-- ERKENNTNISSE-OFFEN: Vor der Archivierung ausfüllen und diese Zeile löschen. -->

Vor der Archivierung vom Agenten auszufüllen. Schreibe so, dass ein Agent, der diesen Task nie gesehen hat, davon bei späteren Tasks profitiert:

- **Umgesetzt (und Abweichungen vom Plan):**
- **Learnings & Stolpersteine:**
- **Wichtige Entscheidungen und ihre Gründe:**
- **Auswirkungen auf Folge-Tasks:**
- **Hinweise zu Tests und Befehlen:**
