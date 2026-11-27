# Task_05: Metadaten: TMDB

> ## ⚠️ PFLICHT – BEVOR DU IRGENDETWAS ANDERES TUST
>
> 1. **Lies als Allererstes die Datei `AGENTS.md` im übergeordneten Ordner `Roadmap/`** (von hier: `../AGENTS.md`) und befolge sie strikt.
> 2. **Deine allererste Aktion** ist, diese Datei in `RUN_Task_05.md` umzubenennen, um den Task als laufend zu markieren. Das passiert **noch bevor irgendein Code geschrieben** wird.

## Ziel

Der Rust-Kern kann über die TMDB-API Serien und Filme suchen sowie Seriendetails, Staffeln und Episoden (Titel, Beschreibung, Laufzeit, Ausstrahlungsdatum, Bilder) laden – auf Deutsch mit englischem Fallback. Antworten werden lokal zwischengespeichert, das Ratenlimit wird eingehalten. Das liefert die Daten für Benennung, Zuordnung und NFO-Dateien.

## Kontext & Abhängigkeiten

- **Voraussetzung:** Task_01 archiviert (Reihenfolge: Task_04 ist ebenfalls archiviert).
- **Relevantes Vorwissen:** Provider-Architektur ist in README als Entscheidung festgehalten. API-Doku: TMDB v3 (`/search/tv`, `/search/movie`, `/tv/{id}`, `/tv/{id}/season/{n}`, `/movie/{id}`, `/configuration`, `append_to_response=images` mit `include_image_language`).

## Umfang

**Gehört dazu:**

- Provider-Trait `MetadataProvider` (Suche, Details Serie/Film, Staffel mit Episoden, Bilder) mit neutralem Datenmodell (Serie, Staffel, Episode, Film, Bild mit Typ/Sprache/Auflösung).
- TMDB-Implementierung mit API-Key (v3-Key oder v4-Read-Token), Sprache `de-DE`, Fallback `en-US` feldweise (leerer Titel/Beschreibung → englisch).
- HTTP-Client (z. B. `reqwest`) mit Timeouts, Wiederholung bei 429/5xx und einfachem Ratenlimit.
- Lokaler Cache (z. B. SQLite oder JSON-Dateien im App-Datenordner) mit Ablaufzeit.
- Speicherung des API-Schlüssels (vorläufig Konfigurationsdatei; Einstellungsseite folgt in Task_15) und verständliche Meldung, wenn er fehlt oder ungültig ist.
- Attribution: TMDB-Hinweis/Logo-Anforderung notieren für die GUI ("This product uses the TMDB API but is not endorsed or certified by TMDB").

**Gehört nicht dazu:**

- TVmaze/Fanart.tv (Task_06), GUI-Suchdialog (Task_07), Bilder-Download ins Archiv (Task_10).

## Umsetzungsschritte

1. [ ] Neutrales Datenmodell und Provider-Trait definieren.
2. [ ] Beispielantworten von TMDB als Test-Fixtures erstellen (Doctor Who 2005, Doctor Who 1963, ein Film; deutsch + englisch) – nur Strukturbeispiele, keine Schlüssel.
3. [ ] TMDB-Client testgetrieben gegen einen Mock-HTTP-Server (z. B. `wiremock`/`httpmock`) implementieren.
4. [ ] Sprach-Fallback feldweise implementieren.
5. [ ] Cache und Ratenlimit implementieren.
6. [ ] Fehlerfälle (kein Key, 401, Netz weg, 404) in verständliche Fehler übersetzen.
7. [ ] Optional: manueller Smoke-Test mit echtem Key, Ergebnis in Notizen protokollieren.

## Tests

Alle Tests dieses Tasks werden permanent in `tests/` im Hauptverzeichnis des Projekts abgelegt (siehe `AGENTS.md`).

- Suche liefert Treffer mit Jahr, Typ (Serie/Film) und Poster-Pfad aus Fixture-Antworten.
- Staffel-Abruf liefert alle Episoden mit Nummer, Titel, Laufzeit.
- Fallback: fehlender deutscher Titel/Beschreibung wird durch englischen ersetzt.
- Cache: zweiter Abruf erzeugt keinen HTTP-Request; abgelaufener Eintrag schon.
- Fehler: 401 → "API-Schlüssel ungültig", Netzfehler → verständlicher Fehler, 429 → Wiederholung.

## Akzeptanzkriterien

Der Task gilt erst als fertig, wenn alle Punkte erfüllt und durch Tests oder einen konkreten Befehl belegt sind:

- [ ] Alle Provider-Tests laufen offline gegen Mock-Server grün.
- [ ] Doctor Who (2005) und (1963) sind als getrennte Serien unterscheidbar (Fixture-Test).
- [ ] Ein fehlender API-Schlüssel erzeugt eine verständliche Meldung (Test).

## Offene Fragen / Annahmen

- Der Nutzer muss einen kostenlosen TMDB-Account und API-Schlüssel anlegen (externe Voraussetzung, nur für manuelle Tests nötig).
- TMDB-Nutzungsbedingungen (private, nicht-kommerzielle Nutzung) vor Umsetzung kurz gegenprüfen und in Notizen festhalten.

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
