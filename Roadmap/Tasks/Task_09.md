# Task_09: Benennung & Ordnerstruktur

> ## ⚠️ PFLICHT – BEVOR DU IRGENDETWAS ANDERES TUST
>
> 1. **Lies als Allererstes die Datei `AGENTS.md` im übergeordneten Ordner `Roadmap/`** (von hier: `../AGENTS.md`) und befolge sie strikt.
> 2. **Deine allererste Aktion** ist, diese Datei in `RUN_Task_09.md` umzubenennen, um den Task als laufend zu markieren. Das passiert **noch bevor irgendein Code geschrieben** wird.

## Ziel

Aus dem bestätigten Zuordnungsplan erzeugt Plattenbau Jellyfin/Kodi-konforme Pfade und Dateinamen für Serien, Filme, Doppelfolgen und Extras, Windows-sicher und mit Kollisionsprüfung, und der Export schreibt die Dateien direkt dorthin.

## Kontext & Abhängigkeiten

- **Voraussetzung:** Task_08 archiviert.
- **Relevantes Vorwissen:** Zuordnungsplan (Task_08), Metadaten (Task_05/06). Jellyfin-Doku zu Benennung von Serien, Filmen und Extras.

## Umfang

**Gehört dazu:**

- Standardschema Serie: `<Ziel>/Serien/<Serie> (<Jahr>)/Season <SS>/<Serie> (<Jahr>) - S<SS>E<EE> - <Episodentitel>.<ext>`; Doppelfolge `S01E01-E02`; Staffel 0 = Specials.
- Standardschema Film: `<Ziel>/Filme/<Titel> (<Jahr>)/<Titel> (<Jahr>).<ext>`.
- Extras: Unterordner `extras`, `featurettes`, `behind the scenes`, `trailers` je nach Kategorie.
- Namensschema per Platzhalter-Vorlage konfigurierbar (z. B. `{serie} ({jahr}) - S{staffel:02}E{episode:02} - {titel}`); Ordnernamen für "Serien"/"Filme" einstellbar.
- Windows-sichere Namen: verbotene Zeichen (`<>:"/\|?*`), reservierte Namen (`CON`, `NUL` …), Punkte/Leerzeichen am Ende, Pfadlängen > 260 (Long-Path-Präfix oder Kürzung).
- Kollisionsprüfung: existierende Datei → Nachfrage (überspringen, überschreiben, umbenennen).

**Gehört nicht dazu:**

- NFO/Bilder (Task_10), Duplikaterkennung über Prüfsummen (Task_14), Einstellungsseite (Task_15) – Vorlage hier über Konfiguration.

## Umsetzungsschritte

1. [ ] Vorlagen-Engine für Namensschema testgetrieben implementieren.
2. [ ] Bereinigung für Windows-Dateinamen implementieren.
3. [ ] Pfadbildung für Serie, Film, Doppelfolge, Special, Extra implementieren.
4. [ ] Kollisionsprüfung und Auswahl in der GUI implementieren.
5. [ ] Export (Task_03/08) an die neuen Zielpfade anbinden; Vorschau der Zielpfade in der Zuordnungstabelle anzeigen.

## Tests

Alle Tests dieses Tasks werden permanent in `tests/` im Hauptverzeichnis des Projekts abgelegt (siehe `AGENTS.md`).

- Pfade für: normale Episode, Doppelfolge, Special (Staffel 0), Film, Extra – exakte Erwartungsstrings.
- Episodentitel mit Sonderzeichen (`Doctor Who: The Day of the Doctor`, `?`, `/`, Umlaute) ergeben gültige Namen; Umlaute bleiben erhalten.
- Reservierte Namen und überlange Pfade werden korrekt behandelt.
- Kollision erkannt; gewählte Strategie wird umgesetzt.
- Integrationstest: Export legt die Datei unter dem erwarteten Pfad an.

## Akzeptanzkriterien

Der Task gilt erst als fertig, wenn alle Punkte erfüllt und durch Tests oder einen konkreten Befehl belegt sind:

- [ ] Für Doctor Who (2005) S01E01 "Rose" entsteht exakt `Serien/Doctor Who (2005)/Season 01/Doctor Who (2005) - S01E01 - Rose.mkv` (Test).
- [ ] Kein erzeugter Name enthält unter Windows ungültige Zeichen (Test mit Zeichentabelle).
- [ ] Alle Tests grün.

## Offene Fragen / Annahmen

- **Annahme:** Ordnernamen "Serien" und "Filme" als Standard (deutsch); Jellyfin erkennt Bibliotheken unabhängig vom Namen.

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
