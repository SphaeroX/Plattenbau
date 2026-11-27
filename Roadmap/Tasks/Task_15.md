# Task_15: Einstellungen & Abschluss-Komfort

> ## ⚠️ PFLICHT – BEVOR DU IRGENDETWAS ANDERES TUST
>
> 1. **Lies als Allererstes die Datei `AGENTS.md` im übergeordneten Ordner `Roadmap/`** (von hier: `../AGENTS.md`) und befolge sie strikt.
> 2. **Deine allererste Aktion** ist, diese Datei in `RUN_Task_15.md` umzubenennen, um den Task als laufend zu markieren. Das passiert **noch bevor irgendein Code geschrieben** wird.

## Ziel

Alle bisher per Konfigurationsdatei gesetzten Werte sind über eine übersichtliche Einstellungsseite änderbar, und der Alltag mit vielen Discs wird bequem: Benachrichtigung bei Fertigstellung, automatisches Auswerfen nach dem Einlesen und ein Abschlussbericht je Sitzung.

## Kontext & Abhängigkeiten

- **Voraussetzung:** Task_13 archiviert (Reihenfolge: Task_14 ebenfalls).
- **Relevantes Vorwissen:** Konfigurationswerte aus Task_01 (FFmpeg-Pfad), Task_02 (Heuristik), Task_05/06 (API-Schlüssel, Sprache), Task_09 (Namensschema, Ordnernamen), Task_11 (Sprachfilter), Task_12 (Standardprofil), Task_13 (Arbeitsordner, Parallelität). Erkenntnisse der archivierten Tasks prüfen, welche Werte tatsächlich entstanden sind.

## Umfang

**Gehört dazu:**

- Einstellungsseite mit Gruppen: Allgemein (Standard-Ziel, Arbeitsordner), Metadaten (Schlüssel TMDB/Fanart.tv mit "Testen"-Knopf, Sprache, Fallback), Benennung (Schema mit Live-Vorschau), Spuren (Sprachfilter), Ausgabe (Standardprofil, Encoder, Parallelität), Erweitert (FFmpeg-Pfad, Heuristik-Schwellen).
- Validierung und Speichern (Konfigurationsdatei im App-Datenordner), API-Schlüssel nicht im Klartext loggen; Speicherung im Windows Credential Manager prüfen.
- Windows-Benachrichtigung bei Job-Ende/Fehler und bei Warteschlange leer.
- Automatisches Auswerfen nach abgeschlossenem Einlesen (abschaltbar).
- Abschlussbericht: Liste archivierter Dateien mit Größe, Dauer, Profil, Warnungen; als Ansicht und als Textdatei im Ziel.
- TMDB-Attribution in einer "Über"-Ansicht.

**Gehört nicht dazu:**

- Mehrsprachige Oberfläche (Oberfläche bleibt Deutsch).

## Umsetzungsschritte

1. [ ] Zentrales Einstellungsmodell mit Standardwerten und Migration (fehlende Felder → Standard) implementieren.
2. [ ] Alle Module auf das zentrale Modell umstellen.
3. [ ] Einstellungsseite in Svelte bauen, inkl. Live-Vorschau des Namensschemas.
4. [ ] Schlüssel-Test-Knopf für TMDB/Fanart.tv implementieren.
5. [ ] Benachrichtigungen (Tauri-Notification-Plugin) und Auto-Auswerfen integrieren.
6. [ ] Abschlussbericht implementieren.
7. [ ] "Über"-Ansicht mit Attribution und Lizenzhinweisen.

## Tests

Alle Tests dieses Tasks werden permanent in `tests/` im Hauptverzeichnis des Projekts abgelegt (siehe `AGENTS.md`).

- Einstellungen: Laden/Speichern, Standardwerte, Migration alter Dateien, ungültige Werte abgelehnt.
- API-Schlüssel erscheinen nicht in Logs (Test auf Log-Ausgabe).
- Bericht enthält alle Jobs einer Sitzung mit korrekten Werten.
- Vitest: Namensschema-Vorschau aktualisiert sich live; Validierungsfehler werden angezeigt.

## Akzeptanzkriterien

Der Task gilt erst als fertig, wenn alle Punkte erfüllt und durch Tests oder einen konkreten Befehl belegt sind:

- [ ] Jeder in früheren Tasks eingeführte Konfigurationswert ist über die GUI änderbar (Checkliste in den Notizen).
- [ ] Nach Fertigstellung eines Jobs erscheint eine Windows-Benachrichtigung (manuelles Protokoll) und ein Bericht (Test).
- [ ] Alle Tests grün.

## Offene Fragen / Annahmen

- Speicherort der API-Schlüssel (Konfigurationsdatei vs. Windows Credential Manager) – Entscheidung hier treffen und in README notieren.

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
