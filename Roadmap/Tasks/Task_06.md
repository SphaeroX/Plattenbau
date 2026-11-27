# Task_06: Metadaten: TVmaze & Fanart.tv

> ## ⚠️ PFLICHT – BEVOR DU IRGENDETWAS ANDERES TUST
>
> 1. **Lies als Allererstes die Datei `AGENTS.md` im übergeordneten Ordner `Roadmap/`** (von hier: `../AGENTS.md`) und befolge sie strikt.
> 2. **Deine allererste Aktion** ist, diese Datei in `RUN_Task_06.md` umzubenennen, um den Task als laufend zu markieren. Das passiert **noch bevor irgendein Code geschrieben** wird.

## Ziel

Neben TMDB stehen TVmaze (Serien, kostenlos, ohne Schlüssel) als Fallback/Abgleich und Fanart.tv (zusätzliches Artwork wie Logo, Banner, Clearart; optional mit kostenlosem Personal-Key) zur Verfügung. Ein Aggregator führt die Ergebnisse nach festen Prioritäten zusammen, sodass Lücken einer Quelle durch eine andere gefüllt werden.

## Kontext & Abhängigkeiten

- **Voraussetzung:** Task_05 archiviert.
- **Relevantes Vorwissen:** Provider-Trait und Datenmodell aus Task_05. TVmaze-API (`/search/shows`, `/shows/{id}/episodes`, `/lookup/shows?thetvdb=` bzw. `?imdb=`), Fanart.tv-API v3 (`/tv/{tvdb_id}`, `/movies/{tmdb_id}`). Fanart.tv indiziert Serien über TheTVDB-IDs – diese liefert TMDB unter `external_ids`.

## Umfang

**Gehört dazu:**

- TVmaze-Provider (Suche, Episodenliste, Bilder); Ratenlimit (~20 Requests/10 s) einhalten.
- Fanart.tv-Provider nur für Artwork; deaktiviert, wenn kein Key hinterlegt.
- ID-Verknüpfung über externe IDs (TMDB `external_ids` → IMDb/TVDB-ID) statt reiner Namenssuche.
- Aggregator mit Prioritäten: Texte TMDB (de → en) → TVmaze (en); Episodenliste TMDB, bei Lücken TVmaze; Artwork TMDB + Fanart.tv.
- Kennzeichnung der Herkunft je Feld (für Fehlersuche und spätere Anzeige).

**Gehört nicht dazu:**

- TheTVDB oder andere kostenpflichtige Quellen.
- GUI (Task_07).

## Umsetzungsschritte

1. [ ] Fixtures für TVmaze und Fanart.tv anlegen (Doctor Who, ein Film).
2. [ ] TVmaze-Provider gegen Mock-Server implementieren.
3. [ ] Fanart.tv-Provider gegen Mock-Server implementieren.
4. [ ] Externe-ID-Abfrage im TMDB-Provider ergänzen.
5. [ ] Aggregator mit Prioritätsregeln implementieren.
6. [ ] Ausfall einer Quelle (Timeout/Fehler) darf den Gesamtabruf nicht abbrechen – nur Warnung.

## Tests

Alle Tests dieses Tasks werden permanent in `tests/` im Hauptverzeichnis des Projekts abgelegt (siehe `AGENTS.md`).

- TVmaze: Episodenliste korrekt gemappt; Ratenlimit greift.
- Fanart.tv: Logo/Banner werden als Bildtypen erkannt; ohne Key wird der Provider übersprungen.
- Aggregator: TMDB-Lücke wird mit TVmaze gefüllt; Herkunftskennzeichnung stimmt; Ausfall einer Quelle → Ergebnis mit Warnung.

## Akzeptanzkriterien

Der Task gilt erst als fertig, wenn alle Punkte erfüllt und durch Tests oder einen konkreten Befehl belegt sind:

- [ ] Aggregierter Abruf für Doctor Who liefert vollständige Episodenlisten auch bei absichtlich lückenhafter TMDB-Fixture (Test).
- [ ] Fehlende/defekte Zweitquelle bricht nichts ab (Test).
- [ ] Alle Tests offline grün.

## Offene Fragen / Annahmen

- Fanart.tv-Key ist optional; Nutzer entscheidet selbst, ob er einen anlegt.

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
