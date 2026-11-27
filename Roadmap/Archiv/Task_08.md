# Task_08: Episodenzuordnung

> ## ⚠️ PFLICHT – BEVOR DU IRGENDETWAS ANDERES TUST
>
> 1. **Lies als Allererstes die Datei `AGENTS.md` im übergeordneten Ordner `Roadmap/`** (von hier: `../AGENTS.md`) und befolge sie strikt.
> 2. **Deine allererste Aktion** ist, diese Datei in `RUN_Task_08.md` umzubenennen, um den Task als laufend zu markieren. Das passiert **noch bevor irgendein Code geschrieben** wird.

## Ziel

Plattenbau schlägt automatisch vor, welcher DVD-Titel welcher Episode entspricht – auf Basis von Laufzeit, Disc-Nummer, Titelreihenfolge und Episodenlaufzeiten aus den Metadaten. Titel mit mehreren Folgen (z. B. Doppelfolgen, Play-All) können anhand der Kapitel geteilt werden, Bonusmaterial wird als Extra erkannt. In einer Zuordnungstabelle bestätigt oder korrigiert der Nutzer jede Zeile per Dropdown. Das ist der fehleranfälligste Teil und braucht gründliche Tests.

## Kontext & Abhängigkeiten

- **Voraussetzung:** Task_03 und Task_07 archiviert.
- **Relevantes Vorwissen:** Titel-Datenmodell (Task_02), Metadaten/Aggregator (Task_05/06), Auswahl Serie/Staffel/Disc (Task_07), Export (Task_03). README-Hinweis zu DVD- vs. Ausstrahlungsreihenfolge.

## Umfang

**Gehört dazu:**

- Zuordnungsalgorithmus: Startepisode aus Disc-Nummer schätzen (Episoden vorheriger Discs berücksichtigen, falls schon archiviert), Titel in Disc-Reihenfolge den Episoden zuordnen, Laufzeitabweichung bewerten (Konfidenz).
- Erkennung von Mehrfachfolgen: Titeldauer ≈ Summe mehrerer Episoden → Vorschlag zum Teilen an Kapitelgrenzen, die den Episodenlaufzeiten am nächsten liegen.
- Extras-Erkennung: Titel, die keiner Episode passen → Kategorie Extra (Featurette, Behind the Scenes, Trailer, Sonstiges).
- Zuordnungstabelle in der GUI: Titel | Laufzeit | vorgeschlagene Episode (Dropdown) | Konfidenz (Ampel) | Aktion (Übernehmen/Extra/Ignorieren/Teilen).
- Export aus Task_03 um Teilbereiche (Start-/Endzeit bzw. Kapitelbereich) erweitern.
- Das bestätigte Ergebnis wird als Zuordnungsplan gespeichert (Eingabe für Task_09).

**Gehört nicht dazu:**

- Dateinamen und Ordnerstruktur (Task_09).
- Vollautomatik ohne Bestätigung.

## Umsetzungsschritte

1. [ ] Datenmodell für Zuordnungsplan definieren (Titel/Abschnitt → Episode(n) oder Extra).
2. [ ] Algorithmus testgetrieben mit Tabellen realistischer Discs entwickeln (normale Staffel-Disc, Disc mit Doppelfolge, Disc mit Play-All, klassische Mehrteiler, Disc mit Extras).
3. [ ] Kapitelbasiertes Teilen inkl. Export-Erweiterung (`-ss`/`-to` bzw. Kapitelauswahl beim Remux) implementieren.
4. [ ] Konfidenzbewertung implementieren.
5. [ ] Tauri-Commands für Vorschlag und Bestätigung bereitstellen.
6. [ ] Zuordnungstabelle in Svelte bauen.
7. [ ] Manuelle Prüfung mit einer echten Serien-Quelle protokollieren.

## Tests

Alle Tests dieses Tasks werden permanent in `tests/` im Hauptverzeichnis des Projekts abgelegt (siehe `AGENTS.md`).

- Algorithmus: für jede Beispiel-Disc ist die erwartete Zuordnung korrekt; Konfidenz niedrig bei Laufzeitabweichung > Schwelle.
- Disc 2 einer Staffel beginnt bei der richtigen Episode, abhängig von der Episodenzahl auf Disc 1.
- Teilen: Play-All-Titel mit 4 Kapiteln-Gruppen wird an den richtigen Kapitelgrenzen geteilt; geteilter Export (Fixture mit Kapiteln) liefert Dateien mit korrekter Dauer.
- Extras werden erkannt und nicht als Episode vorgeschlagen.
- Vitest: Dropdown-Änderung aktualisiert den Plan; Ampel zeigt Konfidenz.

## Akzeptanzkriterien

Der Task gilt erst als fertig, wenn alle Punkte erfüllt und durch Tests oder einen konkreten Befehl belegt sind:

- [ ] Alle Beispiel-Disc-Tabellentests grün.
- [ ] Nutzer kann in der GUI jede Zuordnung ändern, und der gespeicherte Plan spiegelt die Änderung (Test).
- [ ] Geteilter Export erzeugt Dateien mit erwarteter Dauer ± 1 s (Integrationstest).

## Offene Fragen / Annahmen

- **Stand nach Task_03:** Zeitbereich-Export existiert bereits: `ExportJob.range = Some((start, end))` (getestet in `tests/export_remux.rs`). Teilung an Kapiteln braucht nur noch die Auswahl der Grenzen.
- Welche DVD-Struktur Doctor Who-Discs genau haben, ist unbekannt; Beispiel-Tabellen basieren auf typischen Mustern (Annahme). Echte Strukturen sollen bei der manuellen Prüfung ergänzt werden.
- Ob "bereits archivierte Episoden" für die Startepisode genutzt werden, hängt vom Archiv-Index ab, der erst in Task_14 entsteht – hier zunächst nur aus Disc-Nummer und Nutzereingabe.

## Notizen zu diesem Task

- Prüfprotokoll: Algorithmus mit 11 Tabellen-Tests (`tests/matching.rs`), geteilter Export mit echtem FFmpeg (`tests/matching_export.rs`), Tabelle per UI-Test. GUI-Durchklick mit echter Serien-DVD steht aus (kein Material); ein Durchklick mit Testdaten + Live-TVmaze folgt nach Task_10 (siehe dort).

## Abschluss-Checkliste

Reihenfolge und Details stehen in `AGENTS.md`, Abschnitt "Abschluss- und Archivierungs-Workflow".

- [x] Alle Akzeptanzkriterien erfüllt, Tests liegen permanent in `tests/` und laufen grün
- [x] Abschnitt "Erkenntnisse für Folge-Agenten" unten ausgefüllt
- [x] Folge-Tasks und `Roadmap/README.md` geprüft und bei Bedarf angepasst
- [x] Datei ohne `RUN_` nach `Roadmap/Archiv/` verschoben

## Erkenntnisse für Folge-Agenten

- **Umgesetzt (und Abweichungen vom Plan):** `plattenbau_core::matching`: `Assignment` (`episodes{season, numbers}` | `extra{extra, name}` | `movie` | `ignore`), `PlanItem{title_number, part, range, duration_secs, assignment, confidence, deviation_secs}`, `MatchPlan`, `MatchRules` (±10 % bzw. mind. 180 s; Extra unter 50 % Episodenlänge; Kapitel-Fang 120 s), `estimate_start_episode`, `propose_series`, `propose_movie`, `jobs_from_plan` (→ `ExportJob`s, ignoriert `ignore`). Doppelfolgen: Teilung an den Kapiteln, die den skalierten Episodenlaufzeiten am nächsten liegen; ohne passende Kapitel eine Datei mit `numbers: [a, b]`. Tauri: `propose_plan`, `export_plan` (Dateinamen noch vorläufig `<quelle>_titleNN[_partK].mkv`). GUI: `MatchTable` (Dropdown je Zeile, Kreis = sicher ≥ 0.7, Quadrat = prüfen), Startepisode-Feld mit „Neu vorschlagen“/„Aus Disc-Nummer schätzen“, Export nach Plan auf der Zuordnungsseite; Zustand `session.season`, `session.plan`, `session.startEpisode`. Die Option „bereits archivierte Episoden“ für die Startepisode folgt mit dem Archiv-Index (Task_14).
- **Learnings & Stolpersteine:** serde: Ein internes Tag `kind` darf nicht gleich heißen wie ein Feld einer Variante → Extra-Feld heißt `extra`. Vom Nutzer gewählte Zuordnung bekommt `confidence = 1`.
- **Wichtige Entscheidungen und ihre Gründe:** Unselektierte (markierte) Titel sind nicht im Plan – die Auswahl passiert in „Neue Disc“. Kein vollautomatischer Export ohne Plan-Ansicht.
- **Auswirkungen auf Folge-Tasks:** Task_09 ersetzt die vorläufigen Namen in `export_plan` durch die Jellyfin-Benennung aus `PlanItem.assignment` + `session.selection` + `session.season` (Episodentitel). Task_13: Warteschlangen-Jobs entstehen aus `jobs_from_plan`. Task_14: Startepisode aus Archiv-Index ableiten.
- **Hinweise zu Tests und Befehlen:** `tests/matching.rs`, `tests/matching_export.rs`, UI `tests/ui/plan.test.ts`, `tests/ui/MatchTable.svelte.test.ts`.
