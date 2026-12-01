# Plattenbau – Roadmap

Projektübergreifendes Gedächtnis. Agenten lesen diese Datei vor jedem Task und aktualisieren sie, wenn sich etwas ergibt, das über einen einzelnen Task hinausgeht. Regeln für die Arbeit: [AGENTS.md](AGENTS.md).

## Projektziel

Plattenbau ist ein Windows-Desktopprogramm (Rust + Tauri), mit dem eine private DVD-Sammlung (Serien wie Doctor Who sowie Filme) sauber benannt, mit Metadaten und Artwork versehen und Jellyfin/Kodi-kompatibel auf einer externen Festplatte archiviert wird. Das Programm soll performant sein und viele Discs hintereinander über eine Warteschlange abarbeiten können.

**Was die Software tut:** Der Nutzer wählt eine Quelle (lesbares DVD-Laufwerk oder ein Ordner mit `VIDEO_TS`-Struktur, ISO oder MKV-Dateien) und einen Zielordner. Plattenbau analysiert die Titel (Laufzeit, Kapitel, Ton- und Untertitelspuren), sucht die Serie bzw. den Film in kostenlosen Online-Datenbanken (TMDB als Hauptquelle, TVmaze als Fallback, Wikidata für übersetzte Titel ohne Schlüssel, Fanart.tv optional für Artwork), schlägt eine Zuordnung DVD-Titel → Episode vor, die der Nutzer bestätigt oder korrigiert, und exportiert dann – wahlweise verlustfrei als MKV (Remux) oder komprimiert als H.265/H.264 in MKV/MP4 mit Qualitätsstufen und Hardware-Beschleunigung. Dateien werden nach Jellyfin-Schema benannt (`Doctor Who (2005)/Season 01/Doctor Who (2005) - S01E01 - Rose.mkv`), dazu kommen `.nfo`-Dateien, Poster, Fanart und Vorschaubilder. Eine GUI zeigt Auswahl, Zuordnung, Warteschlange und Fortschritt.

**Zielgruppe:** Ein einzelner Privatnutzer unter Windows ohne Fachkenntnisse zu Video-Codecs, der seine eigene DVD-Sammlung digitalisieren möchte. Die Oberfläche muss deshalb verständliche Standardwerte und klare Meldungen bieten.

**Nicht-Ziele:**
- ~~Umgehung von Kopierschutz~~ – CSS-geschützte DVDs werden mit libdvdcss entschlüsselt (§ 95a UrhG). Blu-ray bleibt außen vor.
- Blu-ray, ISO-Abbilder als *Ausgabe*, Untertitel-OCR (DVD-Bilduntertitel bleiben Bilduntertitel).
- Kostenpflichtige Metadatenquellen (z. B. TheTVDB mit Abo) – die Provider-Architektur soll sie aber später ermöglichen.
- macOS/Linux, eigener Mediaplayer, Mediaserver-Funktionen.

## Aktueller Status

Stand: 2026-12-01 – **Roadmap abgeschlossen**: alle 20 Tasks erledigt (Nachträge: Task_17 CSS-Entschlüsselung, Task_18 nicht lesbare Titel & manuelle Benennung, Task_19 deutsche Titel über Wikidata, Task_20 Hänger beim Einlesen & Protokolldatei). Offene manuelle Prüfungen siehe „Auffälligkeiten & Details“.

| Task | Titel | Status |
|---|---|---|
| 01 | Projektgerüst & FFmpeg-Anbindung | erledigt |
| 02 | Quelle analysieren | erledigt |
| 03 | Durchstich: verlustfreier MKV-Export | erledigt |
| 04 | Laufwerke & Disc-Erkennung | erledigt |
| 05 | Metadaten: TMDB | erledigt |
| 06 | Metadaten: TVmaze & Fanart.tv | erledigt |
| 07 | Suchdialog in der GUI | erledigt |
| 08 | Episodenzuordnung | erledigt |
| 09 | Benennung & Ordnerstruktur | erledigt |
| 10 | NFO & Artwork | erledigt |
| 11 | Spurenauswahl | erledigt |
| 12 | Komprimierte Profile | erledigt |
| 13 | Warteschlange | erledigt |
| 14 | Archiv-Sicherheit | erledigt |
| 15 | Einstellungen & Abschluss-Komfort | erledigt |
| 16 | Windows-Installer | erledigt |
| 17 | Kopierschutz (CSS) entschlüsseln | erledigt |
| 18 | Nicht lesbare Titel & manuelle Benennung | erledigt |
| 19 | Lokalisierte Titel ohne API-Schlüssel (Wikidata) | erledigt |
| 20 | Hänger beim Einlesen & Protokolldatei | erledigt |

Status ist `offen`, `läuft` (Datei trägt das Präfix `RUN_`) oder `erledigt` (Datei liegt in `Archiv/`). Die Tabelle wird beim Archivieren eines Tasks aktualisiert.

## Taskübergreifende Entwicklungsinfos

Globale Informationen, Architekturentscheidungen und Wissen, das für das gesamte Projekt gilt. Wird laufend ergänzt; jeden Eintrag mit dem Task kennzeichnen, aus dem er stammt.

**Im Interview festgelegt (vor Task_01):**
- **Plattform:** nur Windows (10/11, x64).
- **Stack:** Rust-Kern + Tauri (v2) als Desktop-Hülle; Frontend Svelte + TypeScript (Annahme, in Task_01 bestätigen).
- **Video-Werkzeug:** FFmpeg/ffprobe werden als externe Prozesse angesteuert und mitgeliefert (Tauri-Sidecar). Bevorzugt FFmpeg ≥ 7.1 mit `dvdvideo`-Demuxer (libdvdnav/libdvdread) zum Lesen von DVD-Strukturen; CSS-Entschlüsselung über libdvdcss (statisch bzw. mitgelieferte DLL, Task_17).
- **Metadaten:** TMDB (Hauptquelle, kostenloser API-Schlüssel), TVmaze (kostenlos, ohne Schlüssel, Fallback/Abgleich, nur Englisch), Fanart.tv (optional, kostenloser Personal-Key). Datenquellen hinter einer austauschbaren Schnittstelle (Provider-Trait).
- **Sprache der Metadaten:** Deutsch, Fallback Englisch; in den Einstellungen änderbar.
- **Spuren:** Sprachfilter, Standard Deutsch + Englisch für Ton und Untertitel; vor dem Start änderbar.
- **Ausgabe:** MKV verlustfrei (Remux), H.265/HEVC, H.264 (MKV oder MP4); Qualitätsstufen; Hardware-Encoder automatisch erkennen (NVENC/AMF/QSV), Fallback CPU (x264/x265).
- **Archivstruktur:** Jellyfin/Kodi-Konvention mit `.nfo` + `poster.jpg`/`fanart.jpg`; Episodenschema `SxxEyy`.
- **Zuordnung:** Automatischer Vorschlag + Bestätigung durch den Nutzer.
- **Ablauf:** Warteschlange – nächste Disc einlesen, während die vorherige kodiert wird.
- **Testing:** cargo test (`tests/*.rs`) + Vitest (`tests/ui/`); Befehle in `docs/testing.md`.

**Aus Task_01:**
- Workspace: Root-Paket `plattenbau-core` mit Quellen in `core/src/`, Tauri-App in `src-tauri/` (`plattenbau-app`), Frontend in `src/`. Immer `cargo test --workspace` / `cargo clippy --workspace …`.
- FFmpeg 9.1 (gyan.dev release-full, GPL v3) als Sidecar in `src-tauri/binaries/` (nicht versioniert, `scripts/fetch-ffmpeg.ps1`). Der `dvdvideo`-Demuxer ist vorhanden – DVD-Strukturen werden direkt mit FFmpeg/ffprobe gelesen.
- Externe Programme nur über `plattenbau_core::process::ProcessRunner` (`run` bzw. blockierendes `spawn` mit Zeilen-Callback und `CancelToken`). Tests nutzen Fakes oder `SystemRunner` mit echtem Sidecar.
- Test-Helfer für synthetische Videos: `tests/common/mod.rs`.
- Frontend-Tokens: `src/lib/styles/tokens.css`; Tauri-Aufrufe zentral in `src/lib/api.ts`; Typen in `src/lib/types.ts` spiegeln die serde-Strukturen (camelCase).

**Aus Task_02:**
- Quellen-Modell `plattenbau_core::source` (`SourceAnalysis` → `Title` mit `input: TitleInput`, `chapters`, `video`, `audio`, `subtitles`, `flags`, `selected`). Jeder Export/Encode adressiert Titel über `TitleInput::input_args(true)`.
- Frontend-Zustand zentral in `src/lib/session.svelte.ts` (`session.page`, `session.light`, `session.analysis`); Seiten liegen in `src/lib/pages/`, Navigation über `Sidebar`.
- UI-Tests: `tests/ui/setup.ts` räumt nach jedem Test auf; Tests mit Runes-Zustand heißen `*.svelte.test.ts`.

**Aus Task_03:**
- Exporte laufen über `plattenbau_core::export::ExportJob { title, output, range }`; FFmpeg-Aufrufe mit Fortschritt über `run_ffmpeg_with_progress` (löscht Teil-Dateien bei Fehler/Abbruch). Fortschritts-Events tragen `percent`, `etaSecs`, `speed`.
- E2E-Prüfung in der echten App: Testdaten unter `tests/fixtures/generated/e2e/` ablegen (ignoriert), App mit `npm run tauri dev` starten.

**Aus Task_04:**
- Laufwerke über `plattenbau_core::drives` (`SystemDrives`, `diff_drives`, `classify_read_error`). Kopierschutz-Erkennung zentral in `classify_read_error`; CSS-Entschlüsselung und Retry-Methoden in `plattenbau_core::dvd` (Task_17).

**Aus Task_05:**
- Metadaten über `plattenbau_core::metadata` (Trait `MetadataProvider`, `HttpClient` mit Cache/Ratenlimit/Retry, `TmdbProvider`). Offline-Tests mit `tests/common/http.rs::TestServer`.
- Einstellungen: `plattenbau_core::settings::Settings` (JSON; API-Schlüssel nie loggen – `Debug` maskiert sie).

**Aus Task_06:**
- Für die App immer `metadata::MetadataService` nutzen (TMDB → TVmaze-Lückenfüller → Fanart.tv-Artwork); Ergebnisse tragen `warnings` für nicht erreichbare Zweitquellen.

**Aus Task_07:**
- Tauri-Commands sind nach Bereichen aufgeteilt (`src-tauri/src/lib.rs` + `meta.rs`); neue Bereiche bekommen eigene Module. Einstellungen liegen in `<AppData>/settings.json`, Metadaten-Cache in `<AppCache>/metadata`.
- Ausgewählte Serie/Film: `session.selection` (`MediaSelection`) im Frontend.

**Aus Task_08:**
- Zuordnungsplan `matching::MatchPlan` ist die Brücke zwischen Analyse und Export: `jobs_from_plan(plan, titles, output_for)` erzeugt die `ExportJob`s (inkl. Teil-Bereiche).

**Aus Task_09:**
- Archivpfade ausschließlich über `naming::item_path` (Jellyfin-Schema, Windows-sicher, ≤ 240 Zeichen); Kollisionen über `naming::resolve_collision`. Vorlagen in `Settings.naming`.

**Aus Task_10:**
- NFO/Artwork über `nfo::write_archive_metadata` nach dem Video-Export. E2E-Durchklick (Task_07–10) mit Live-TVmaze erfolgreich – Ablauf siehe `Archiv/Task_10.md`.

**Aus Task_11:**
- Ablauf in der GUI: Neue Disc → Zuordnung → Ausgabe (Spuren, später Profil, Export). Spuren je Titel in `Title.tracks`; FFmpeg-Mapping zentral in `export::stream_args`.

**Aus Task_12:**
- Komprimierte Ausgabe über `encode::OutputProfile` + `run_encode`; Hardware-Encoder nur per Probe-Encode (`detect_hw_encoders`). Entwicklungsrechner: RTX 4080 (NVENC) + Intel-QSV.

**Aus Task_13:**
- Alle Exporte laufen über die Warteschlange (`core::queue` + `src-tauri/src/queue_cmds.rs`); Persistenz in `%APPDATA%/de.plattenbau.app/queue.json`. Disc + Profil → erst verlustfrei in den Arbeitsordner (`-map 0`), dann kodieren.

**Aus Task_14:**
- FFmpeg schreibt immer `<datei>.part` → Umbenennen nach Erfolg. Prüfsummen (BLAKE3) im Manifest `<Serie|Film>/.plattenbau/manifest.json`; `archive::verify_archive` prüft das Archiv.

**Aus Task_15:**
- Alle Einstellungen in `Settings` (validiert in `Settings::validate`), GUI `pages/SettingsPage.svelte`. API-Schlüssel bewusst in `settings.json` (nie geloggt).

**Aus Task_16:**
- Installer per `npm run tauri build` (NSIS, pro Benutzer), Prüfung mit `scripts/verify-bundle.ps1`; Lizenzdateien unter `licenses/` im Installationsordner.

**Aus Task_19:**
- `metadata::WikidataLocalizer` (SPARQL, ohne Schlüssel) übersetzt englische TVmaze-Titel in die Metadatensprache; `MetadataService::with_localizer`. Zuordnung über den englischen Titel, weil Wikidata Staffeln teils anders zählt (Doctor Who 2005 = Staffel 27 ff.). Beschreibungen bleiben ohne TMDB Englisch. Episoden mit übersetztem Titel tragen `source` `…+wikidata`.

**Aus Task_20:**
- Protokolldatei `%LOCALAPPDATA%\de.plattenbau.app\logs\plattenbau.log` (`applog::FileLog`): jeder FFmpeg-/ffprobe-Aufruf mit Befehlszeile, stderr, Fortschritt pro Minute und Ergebnis. In der Tauri-Schicht Programme nur über `crate::runner(app)` starten und Ereignisse mit `crate::log(app, …)` festhalten (Englisch, nie API-Schlüssel).
- FFmpeg-Kindprozesse hängen an einem Windows-Job-Objekt und enden mit der App. Nie zwei Leser auf dieselbe Disc (`Queue::reads_from`, `DirectUse`).
- Wächter: 15 min ohne Fortschritt → Job schlägt mit `ExportError::Stalled` fehl (`export::Patience`).
- Nur eine App-Instanz (`tauri-plugin-single-instance`).
- Jobs nur über `queue::claim` starten; ein Lauf ändert den Status nur, solange der Job in seinem Laufzustand ist.

## Auffälligkeiten & Details

- **Offen (manuell):** Task_20 auf dem Windows-Rechner mit echter DVD prüfen: App während des Einlesens schließen → im Task-Manager läuft kein `ffmpeg` mehr; Protokolldatei enthält den Lauf; Schnell-Export während des Einlesens wird abgelehnt.

- **Offen (manuell):** Installer auf frischem System (VM/zweiter Rechner) installieren und deinstallieren.
- **Offen (manuell):** Windows-Benachrichtigung und Auto-Auswerfen im echten Betrieb beobachten.
- **Offen (manuell):** Qualitätsstufen mit einer echten DVD-Episode prüfen (CRF/CQ-Startwerte ggf. anpassen).
- **Offen (manuell):** Noch kein echter TMDB-API-Schlüssel – Live-Test der Metadaten ausstehend (`PLATTENBAU_TMDB_KEY` setzen).
- **Offen (manuell):** Der Entwicklungsrechner hat kein DVD-Laufwerk – Laufwerksfunktionen (Task_04) mit USB-Laufwerk prüfen. Test mit einem echten, ungeschützten `VIDEO_TS`-Ordner bzw. einer echten DVD steht aus – es gibt kein Testmaterial; automatische DVD-Tests nutzen nachgebaute IFO-/ffprobe-Daten.

Dinge, die global noch zu beachten sind: Besonderheiten, bekannte Einschränkungen, kleinere Details. Wird laufend ergänzt.

- **Kopierschutz:** Kommerzielle DVDs (auch Doctor Who) sind meist CSS-geschützt. Plattenbau entschlüsselt sie mit libdvdcss: Standardverfahren, bei Fehlschlag automatisch `DVDCSS_METHOD=key` und dann `title`; ein einzelner unlesbarer Titel bricht die Analyse nicht ab. Bleibt alles unlesbar, kommt eine verständliche Meldung. libdvdcss steckt statisch im ausgelieferten FFmpeg und liegt zusätzlich als `libdvdcss-2.dll` bei.
- **DVD-Reihenfolge ≠ Ausstrahlungsreihenfolge:** Episoden können auf Discs anders sortiert, mehrfach in einem Titel oder über Discs verteilt sein. Doctor Who ist der Härtetest: klassische Serie (1963) und neue Serie (2005) sind getrennte Einträge, viele mehrteilige Geschichten.
- **Gute Testfälle:** Doctor Who (2005), Doctor Who (1963), mindestens ein Film.
- **MP4 + DVD-Untertitel:** MP4 kann keine VobSub-Bilduntertitel aufnehmen – bei MP4-Ausgabe muss die GUI das klar anzeigen.
- **PAL/Interlacing:** DVDs sind meist interlaced (576i/25); bei komprimierter Ausgabe muss deinterlaced werden, beim Remux nicht.
- **Projekt-Setup** (Git, `.gitignore`, `docs/`, Root-`AGENTS.md`, Werkzeugkonfiguration) wurde nach der Roadmap mit `project-init` erledigt. Projektweite Regeln stehen in der Root-`AGENTS.md` und in `docs/`; das Oberflächen-Design in `docs/design.md`.
