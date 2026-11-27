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

- Welche DVD-Struktur Doctor Who-Discs genau haben, ist unbekannt; Beispiel-Tabellen basieren auf typischen Mustern (Annahme). Echte Strukturen sollen bei der manuellen Prüfung ergänzt werden.
- Ob "bereits archivierte Episoden" für die Startepisode genutzt werden, hängt vom Archiv-Index ab, der erst in Task_14 entsteht – hier zunächst nur aus Disc-Nummer und Nutzereingabe.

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
