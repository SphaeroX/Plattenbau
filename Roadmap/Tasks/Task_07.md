# Task_07: Suchdialog in der GUI

> ## ⚠️ PFLICHT – BEVOR DU IRGENDETWAS ANDERES TUST
>
> 1. **Lies als Allererstes die Datei `AGENTS.md` im übergeordneten Ordner `Roadmap/`** (von hier: `../AGENTS.md`) und befolge sie strikt.
> 2. **Deine allererste Aktion** ist, diese Datei in `RUN_Task_07.md` umzubenennen, um den Task als laufend zu markieren. Das passiert **noch bevor irgendein Code geschrieben** wird.

## Ziel

Nach dem Analysieren einer Quelle schlägt Plattenbau aus Disc- bzw. Ordnernamen einen Suchbegriff vor (z. B. `DOCTOR_WHO_S1_D2` → "Doctor Who", Staffel 1, Disc 2), zeigt Treffer mit Cover, Jahr und Kurzbeschreibung und lässt den Nutzer Film oder Serie inklusive Staffel und Disc-Nummer festlegen. Diese Auswahl ist die Eingabe für die Episodenzuordnung.

## Kontext & Abhängigkeiten

- **Voraussetzung:** Task_02 und Task_05 archiviert (Reihenfolge: Task_06 ebenfalls).
- **Relevantes Vorwissen:** Aggregator aus Task_06, Analyse aus Task_02, Laufwerks-Label aus Task_04.

## Umfang

**Gehört dazu:**

- Parser für Disc-/Ordnernamen: Unterstriche/Punkte, Staffel-/Disc-Muster (`S1`, `SEASON_1`, `STAFFEL1`, `D2`, `DISC2`, `VOL_3`), Jahreszahlen, Rauschen wie `PAL`, `DVD`, Region.
- Suchdialog: vorbefülltes Suchfeld, Umschalter Serie/Film/automatisch, Trefferliste mit Poster-Vorschau, Jahr, Beschreibung.
- Auswahl von Staffel und Disc-Nummer (vorbefüllt aus dem Parser) bei Serien.
- Merken der Auswahl pro Quelle für die nächsten Schritte (Sitzungszustand im Kern).

**Gehört nicht dazu:**

- Die eigentliche Zuordnung Titel → Episode (Task_08).

## Umsetzungsschritte

1. [ ] Namensparser testgetrieben implementieren (Tabelle realistischer Disc-Labels).
2. [ ] Tauri-Commands für Suche und Auswahl bereitstellen.
3. [ ] Svelte-Dialog mit Trefferkarten bauen; Poster über TMDB-Bild-URLs in kleiner Größe laden.
4. [ ] Auswahl in den Sitzungszustand übernehmen und anzeigen.
5. [ ] Manuelle Prüfung mit echtem Key in den Notizen protokollieren.

## Tests

Alle Tests dieses Tasks werden permanent in `tests/` im Hauptverzeichnis des Projekts abgelegt (siehe `AGENTS.md`).

- Namensparser: mindestens 15 realistische Labels (inkl. Doctor Who klassisch/neu) → erwarteter Suchbegriff, Staffel, Disc.
- Vitest: Dialog zeigt gemockte Treffer, Auswahl löst Command mit richtiger ID/Staffel/Disc aus.
- Kern: Sitzungszustand speichert die Auswahl korrekt.

## Akzeptanzkriterien

Der Task gilt erst als fertig, wenn alle Punkte erfüllt und durch Tests oder einen konkreten Befehl belegt sind:

- [ ] Für `DOCTOR_WHO_S1_D2` wird "Doctor Who", Staffel 1, Disc 2 vorgeschlagen (Test).
- [ ] Nutzer kann Serie oder Film wählen; Auswahl wird gespeichert (Test).
- [ ] Alle Tests grün.

## Offene Fragen / Annahmen

- Bei mehrdeutigen Treffern wie Doctor Who (1963 vs. 2005) entscheidet immer der Nutzer; kein automatisches Wählen.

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
