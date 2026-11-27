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

- **E2E-Prüfprotokoll (2026-11-27, echte App, Live-TVmaze, ohne TMDB-Schlüssel), deckt Task_07–10 ab:** Ordner `tests/fixtures/generated/e2e/DOCTOR_WHO_S1_D1` gewählt → 2 Titel analysiert → „Weiter: Serie erkennen“ → Suche automatisch „Doctor Who“, Typ Serie, Staffel 1, Disc 1; Hinweis „TMDB: kein API-Schlüssel“; 10 TVmaze-Treffer mit Postern → „Doctor Who (2005)“ gewählt → Vorschlag „Extra · Sonstiges“ für den 2-min-Titel (korrekt) → per Dropdown auf „S01E01 · Rose“ geändert (grün, Zielspalte zeigt „Doctor Who (2005) - S01E01 - Rose.mkv“) → Export. Ergebnis im Archiv: `Serien/Doctor Who (2005)/tvshow.nfo` (TVmaze-Texte, Genres, BBC One, IMDb/TVDB/TVmaze-Ids), `poster.jpg` (1920×2880), `Season 01/Doctor Who (2005) - S01E01 - Rose.mkv`, `.nfo` (Titel, Plot, Ausstrahlung, Laufzeit) und `-thumb.jpg` (TVmaze-Still). Gefundene Kleinigkeit: überflüssige Warnung „keine TMDB-Id“ bei TVmaze-Serien → behoben (Test `tvmaze_only_series_loads_seasons_without_tmdb_warning`).

## Abschluss-Checkliste

Reihenfolge und Details stehen in `AGENTS.md`, Abschnitt "Abschluss- und Archivierungs-Workflow".

- [x] Alle Akzeptanzkriterien erfüllt, Tests liegen permanent in `tests/` und laufen grün
- [x] Abschnitt "Erkenntnisse für Folge-Agenten" unten ausgefüllt
- [x] Folge-Tasks und `Roadmap/README.md` geprüft und bei Bedarf angepasst
- [x] Datei ohne `RUN_` nach `Roadmap/Archiv/` verschoben

## Erkenntnisse für Folge-Agenten

- **Umgesetzt (und Abweichungen vom Plan):** `plattenbau_core::nfo`: `tvshow_nfo`, `episode_nfo` (mehrere `<episodedetails>` für Doppelfolgen), `movie_nfo`, `xml_escape`, `write_archive_metadata(http, runner, ffmpeg, MetadataInput::{Series{series, season}|Movie{movie}}, &[ArchiveItem{video, season, episodes}])` → Liste von Warnungen (bricht nie ab). Bilder: Serien-/Filmordner `poster`, `fanart`, `logo`, `banner`, `clearart` (Endung aus URL), `seasonNN-poster.jpg` bzw. `season-specials-poster.jpg`, je Episode `<basis>.nfo` + `<basis>-thumb.jpg`; vorhandene Dateien werden nicht neu geladen. Fallback-Thumb per FFmpeg (`bwdif=deint=interlaced,thumbnail,scale=640:-2`). `HttpClient::get_bytes`. Tauri `export_plan` schreibt Metadaten nach erfolgreichem Export und gibt `warnings` zurück; GUI zeigt sie.
- **Learnings & Stolpersteine:** NFO-`uniqueid default="true"` geht an die erste vorhandene Id (TMDB vor IMDb …). Für TVmaze-Serien ohne TMDB-Id lädt `season()` jetzt ohne Warnung direkt TVmaze. Bei Python-Ersetzungen in `lib.rs` nach `cargo fmt` stimmen Mehrzeilen-Muster oft nicht mehr – dann mit dem Edit-Tool arbeiten.
- **Wichtige Entscheidungen und ihre Gründe:** Keine eingebetteten Cover in MKV (Jellyfin/Kodi lesen die Dateien daneben). NFO wird bei jedem Export neu geschrieben (kleine Datei, aktuelle Metadaten), Bilder nur einmal.
- **Auswirkungen auf Folge-Tasks:** Task_13: Metadaten-Schreiben gehört zum Job-Ende (nach dem Video). Task_14: `.part`-Dateien erst nach Umbenennen an `write_archive_metadata` geben; Manifest kann NFO/Bilder mit aufnehmen.
- **Hinweise zu Tests und Befehlen:** `tests/nfo.rs` (XML mit `roxmltree` als dev-dependency geprüft, Bilder über `TestServer`).
