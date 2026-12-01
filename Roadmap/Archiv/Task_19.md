# Task_19 – Lokalisierte Titel ohne API-Schlüssel (Wikidata)

## Ziel

Ohne TMDB-Schlüssel kommen alle Serien- und Episodentitel von TVmaze und damit nur
auf Englisch. Plattenbau soll Serien- und Episodentitel trotzdem in der
eingestellten Metadatensprache (Standard Deutsch) liefern, ohne API-Schlüssel und
ohne kostenpflichtigen Dienst.

## Hintergrund

- TVmaze kennt nur englische Titel; die AKA-Liste (`/shows/:id/akas`) ist lückenhaft
  (bei Doctor Who z. B. kein deutscher Eintrag).
- Wikidata (frei, ohne Schlüssel, CC0) hat für viele Serien Episoden-Objekte mit
  Beschriftungen in vielen Sprachen und Verweisen auf TVmaze (`P8600`), TheTVDB
  (`P4835`) und IMDb (`P345`). Stichprobe (2026-12-01), Episoden mit deutschem
  Titel: Doctor Who (2005) 304/320, Friends 253/255, Die Simpsons 770/863,
  Breaking Bad 60/62.
- Die Staffelzählung auf Wikidata weicht teils ab (Doctor Who 2005: Staffel 27 statt
  1, durchgehende Zählung mit der klassischen Serie). Deshalb wird über den
  englischen Titel zugeordnet, nicht über Staffel/Nummer.
- Maschinelle Übersetzung wurde verworfen: offizielle deutsche Titel weichen fast
  immer von einer wörtlichen Übersetzung ab, und freie Dienste brauchen Schlüssel
  oder haben enge Limits.

## Umsetzung (TDD)

1. Neues Core-Modul `metadata::wikidata` mit `WikidataLocalizer`: eine
   SPARQL-Abfrage pro Serie (über `HttpClient`, also mit Cache, Ratenlimit und Retry)
   liefert Serientitel (Label, sonst Titel des Wikipedia-Artikels) und Episoden mit
   Titel in der Zielsprache und auf Englisch.
2. `LocalizedSeries::apply_to_series` / `apply_to_season`: Titel ersetzen, wenn der
   vorhandene Titel dem englischen Wikidata-Titel entspricht (normalisiert); fehlt
   der englische Titel, Zuordnung über Staffel + Episode. Fehlt die Übersetzung,
   bleibt der englische Titel.
3. `MetadataService::with_localizer`: Serien aus TVmaze bekommen den lokalisierten
   Titel (`original_title` bleibt Englisch), Staffeln mit TVmaze-Episoden die
   lokalisierten Episodentitel. Ausfall von Wikidata → nur Warnung.
4. App: Localizer aus `Settings.metadata_language` (ISO 639-1), bei Englisch keiner.
5. Doku aktualisieren (Architektur, README, Roadmap).

## Tests

- `tests/metadata_wikidata.rs` (Fixture `tests/fixtures/wikidata/` aus echter
  Antwort gekürzt; bei „Aliens of London“ wurde das deutsche Label entfernt, um den
  Fallback zu prüfen).

## Erkenntnisse für Folge-Agenten

- Wikidata-SPARQL (`query.wikidata.org`) braucht einen aussagekräftigen User-Agent und
  antwortet bei vielen Anfragen kurz mit HTTP 429 (HTML-Seite). `HttpClient` behandelt
  das wie andere Ratenlimits; der Plattencache (7 Tage) verhindert Wiederholungen.
- Eine Abfrage liefert pro Episode mehrere Zeilen (mehrere Staffel-Zuordnungen); doppelte
  Positionen werden beim Einlesen entfernt.
- Serien ohne Label in der Zielsprache (z. B. Friends auf Deutsch) bekommen den Titel des
  Wikipedia-Artikels ohne Klammerzusatz („Lost (Fernsehserie)“ → „Lost“).
- Wikipedia-Artikelauszüge für deutsche Beschreibungen wurden verworfen: die
  MediaWiki-API drosselt geteilte IPs schnell, und Episodenbeschreibungen fehlen dort meist.
- Live geprüft (2026-12-01): Doctor Who (TVmaze 210) S01 → „Das Ende der Welt“,
  „Die rastlosen Toten“, „Aliens in London“; Breaking Bad S01 vollständig deutsch.
- In der Linux-Cloud-Umgebung lassen sich `src-tauri` und FFmpeg-Tests nicht ausführen
  (GTK fehlt, kein Sidecar, kein `cmd`); `cargo test -p plattenbau-core` ohne diese
  Tests ist grün. Vollständige Suite unter Windows laufen lassen.

## Manuelles Prüfprotokoll

1. Einstellungen: kein TMDB-Schlüssel, Metadatensprache `de-DE`.
2. „Doctor Who“ suchen, TVmaze-Treffer wählen → Staffel 1 zeigt deutsche Episodentitel.
3. Metadatensprache `en-US` → englische Titel, keine Wikidata-Anfrage.
