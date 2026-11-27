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

- Prüfprotokoll: Offline gegen `TestServer` mit TVmaze-/Fanart.tv-förmigen Fixtures (`tests/fixtures/tvmaze/`, `tests/fixtures/fanart/`). Live-Abfragen ausstehend (siehe README, kein TMDB-/Fanart-Schlüssel vorhanden; TVmaze bräuchte keinen, wird aber erst mit der GUI in Task_07 genutzt).

## Abschluss-Checkliste

Reihenfolge und Details stehen in `AGENTS.md`, Abschnitt "Abschluss- und Archivierungs-Workflow".

- [x] Alle Akzeptanzkriterien erfüllt, Tests liegen permanent in `tests/` und laufen grün
- [x] Abschnitt "Erkenntnisse für Folge-Agenten" unten ausgefüllt
- [x] Folge-Tasks und `Roadmap/README.md` geprüft und bei Bedarf angepasst
- [x] Datei ohne `RUN_` nach `Roadmap/Archiv/` verschoben

## Erkenntnisse für Folge-Agenten

- **Umgesetzt (und Abweichungen vom Plan):** `TvmazeProvider` (implementiert `MetadataProvider`, Filme → leer/NotFound; `lookup(&ExternalIds)` über `thetvdb`/`imdb`), Trait `ArtworkProvider` + `FanartProvider` (ohne Schlüssel → leere Liste ohne Anfrage; 404 → leer; Sortierung: bevorzugte Sprache, `en`, sprachlos, Rest, dann Likes), `MetadataService` (Aggregator mit `SearchOutcome`/`SeriesOutcome`/`SeasonOutcome`/`MovieOutcome`, jeweils mit `warnings`). `Episode.source` = `tmdb` | `tvmaze` | `tmdb+tvmaze`. `strip_html` für TVmaze-Texte.
- **Learnings & Stolpersteine:** Ist TVmaze beim Laden der Serie nicht erreichbar, fehlt `ids.tvmaze` – `season()` versucht den Lookup deshalb bei Lücken erneut. TVmaze-Episoden ohne `number` (Specials) werden ignoriert.
- **Wichtige Entscheidungen und ihre Gründe:** TVmaze wird für Staffeln nur bei Lücken gefragt (weniger Anfragen, Ratenlimit 20/10 s). Suche: TMDB zuerst; ohne Schlüssel/Treffer → TVmaze-Treffer (`provider: "tvmaze"`), dann `series_from_tvmaze(id)`. `extra_images` enthält nur Logo/Banner/ClearArt; Fanart aus Fanart.tv nur, wenn TMDB keines hat.
- **Auswirkungen auf Folge-Tasks:** Task_07: Tauri baut einen `MetadataService` aus `Settings` (TMDB-Key, Fanart-Key, Sprache) + `HttpClient` mit Cache-Ordner im App-Datenordner; Suchtreffer tragen `provider`, damit die Detailabfrage den richtigen Weg nimmt. Task_10: Bilder aus `poster`, `fanart`, `extra_images` (erste je Art), `Episode.still`.
- **Hinweise zu Tests und Befehlen:** `tests/metadata_sources.rs` (ein `TestServer` für alle drei APIs, Schalter für Lücke/Ausfall).
