# Task_10: NFO & Artwork

> ## ⚠️ PFLICHT – BEVOR DU IRGENDETWAS ANDERES TUST
>
> 1. **Lies als Allererstes die Datei `AGENTS.md` im übergeordneten Ordner `Roadmap/`** (von hier: `../AGENTS.md`) und befolge sie strikt.
> 2. **Deine allererste Aktion** ist, diese Datei in `RUN_Task_10.md` umzubenennen, um den Task als laufend zu markieren. Das passiert **noch bevor irgendein Code geschrieben** wird.

## Ziel

Zu jeder archivierten Serie, Staffel, Episode und jedem Film legt Plattenbau Kodi/Jellyfin-kompatible `.nfo`-Dateien und Bilder ab (Poster, Fanart, Staffel-Poster, Episoden-Vorschaubilder, optional Logo/Banner von Fanart.tv), sodass das Archiv auch ohne Internet vollständig beschrieben ist.

## Kontext & Abhängigkeiten

- **Voraussetzung:** Task_06 und Task_09 archiviert.
- **Relevantes Vorwissen:** Aggregator (Task_06), Pfadbildung (Task_09). Kodi-NFO-Format (`tvshow.nfo`, `<episodedetails>`, `<movie>`, `<uniqueid type="tmdb">`).

## Umfang

**Gehört dazu:**

- NFO-Erzeugung: `tvshow.nfo` (Titel, Originaltitel, Jahr, Beschreibung, Genres, Studio, IDs), Episoden-`.nfo` (gleicher Basisname wie die Videodatei; Titel, Staffel, Episode, Beschreibung, Ausstrahlung, Laufzeit), `movie.nfo` bzw. `<Film>.nfo`.
- Bilder: `poster.jpg`, `fanart.jpg` im Serien-/Filmordner, `seasonNN-poster.jpg`, `<Episodenbasis>-thumb.jpg`, `logo.png`/`banner.jpg` falls vorhanden.
- Download mit Größenwahl (Original vs. reduziert), Wiederholung bei Fehlern, kein erneuter Download, wenn Datei existiert.
- Fehlt ein Episodenbild, optional Vorschaubild per FFmpeg aus dem Video erzeugen (Frame bei ~10 % der Laufzeit).
- Sauberes XML (UTF-8, Escaping).

**Gehört nicht dazu:**

- Eingebettete Cover/Tags in MKV/MP4 (kann in Task_12 ergänzt werden, falls gewünscht).

## Umsetzungsschritte

1. [ ] NFO-Serializer testgetrieben implementieren (Snapshot-Vergleich mit Erwartungsdateien).
2. [ ] Bild-Downloader gegen Mock-Server implementieren.
3. [ ] Fallback-Vorschaubild per FFmpeg implementieren.
4. [ ] In den Export-Ablauf integrieren (nach erfolgreichem Video-Export; Serien-Dateien nur einmal pro Serie/Staffel).
5. [ ] Manuelle Prüfung: Testarchiv in Jellyfin (falls vorhanden) oder Kodi einlesen und Ergebnis protokollieren.

## Tests

Alle Tests dieses Tasks werden permanent in `tests/` im Hauptverzeichnis des Projekts abgelegt (siehe `AGENTS.md`).

- NFO-Snapshots für Serie, Episode, Film; Sonderzeichen korrekt escaped; XML ist wohlgeformt (Parser-Test).
- Downloader: richtige Dateinamen und Ablageorte; vorhandene Dateien werden nicht neu geladen; Fehler → Warnung, kein Abbruch.
- Fallback-Thumb aus Fixture-Video wird erzeugt.

## Akzeptanzkriterien

Der Task gilt erst als fertig, wenn alle Punkte erfüllt und durch Tests oder einen konkreten Befehl belegt sind:

- [ ] Nach Export einer Fixture-Episode liegen Videodatei, Episoden-NFO und Thumb nebeneinander, `tvshow.nfo` und `poster.jpg` im Serienordner (Integrationstest mit Mock-Metadaten).
- [ ] Alle Tests grün.

## Offene Fragen / Annahmen

- Ob der Nutzer Jellyfin bereits nutzt, ist offen; für die manuelle Prüfung genügt die Strukturprüfung, falls nicht.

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
