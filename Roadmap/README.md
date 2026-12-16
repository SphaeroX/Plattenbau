# Plattenbau – Roadmap

Projektübergreifendes Gedächtnis. Agenten lesen diese Datei vor jedem Task und aktualisieren sie, wenn sich etwas ergibt, das über einen einzelnen Task hinausgeht. Regeln für die Arbeit: [AGENTS.md](AGENTS.md).

## Projektziel

Plattenbau ist ein Windows-Desktopprogramm (Rust + Tauri), mit dem eine private DVD- und Blu-ray-Sammlung (Serien wie Doctor Who sowie Filme) sauber benannt, mit Metadaten und Artwork versehen und Jellyfin/Kodi-kompatibel auf einer externen Festplatte archiviert wird. Das Programm soll performant sein und viele Discs hintereinander über eine Warteschlange abarbeiten können.

**Was die Software tut:** Der Nutzer wählt eine Quelle (lesbares DVD-/Blu-ray-Laufwerk oder ein Ordner mit `VIDEO_TS`- bzw. `BDMV`-Struktur, ISO oder MKV-Dateien) und einen Zielordner. Plattenbau analysiert die Titel (Laufzeit, Kapitel, Ton- und Untertitelspuren), sucht die Serie bzw. den Film in kostenlosen Online-Datenbanken (TMDB als Hauptquelle, TVmaze als Fallback, Wikidata für übersetzte Titel ohne Schlüssel, Fanart.tv optional für Artwork), schlägt eine Zuordnung DVD-Titel → Episode vor, die der Nutzer bestätigt oder korrigiert, und exportiert dann – wahlweise verlustfrei als MKV (Remux) oder komprimiert als H.265/H.264 in MKV/MP4 mit Qualitätsstufen und Hardware-Beschleunigung. Dateien werden nach Jellyfin-Schema benannt (`Doctor Who (2005)/Season 01/Doctor Who (2005) - S01E01 - Rose.mkv`), dazu kommen `.nfo`-Dateien, Poster, Fanart und Vorschaubilder. Eine GUI zeigt Auswahl, Zuordnung, Warteschlange und Fortschritt.

**Zielgruppe:** Ein einzelner Privatnutzer unter Windows ohne Fachkenntnisse zu Video-Codecs, der seine eigene DVD-/Blu-ray-Sammlung digitalisieren möchte. Die Oberfläche muss deshalb verständliche Standardwerte und klare Meldungen bieten.

**Nicht-Ziele:**
- Untertitel-OCR (DVD-Bilduntertitel bleiben Bilduntertitel), BD-J-Menüs, Cinavia-Entfernung, eigener Filtertreiber. ISO-Abbilder als Ausgabe standen hier ursprünglich als Nicht-Ziel; mit Task_52 (Phase 6) werden entschlüsselte Blu-ray-Strukturen wieder als ISO geschrieben.
- Kostenpflichtige Metadatenquellen (z. B. TheTVDB mit Abo) – die Provider-Architektur soll sie aber später ermöglichen.
- macOS/Linux, eigener Mediaplayer, Mediaserver-Funktionen.

**Kopierschutz:** CSS-geschützte DVDs werden mit libdvdcss entschlüsselt. Blu-rays werden über libbluray/libaacs/libbdplus, die Community-Schlüsseldatenbank (KEYDB) und optionale Backends entschlüsselt; DVD-Strukturschutz wird mit Fehlertoleranz übersprungen und gemeldet. Plattenbau macht legale Privatkopien eigener Discs - wie DVDFab, nur offen. Grenzen und Quellen in [../docs/bluray.md](../docs/bluray.md), Abdeckung in [../docs/bluray-verification.md](../docs/bluray-verification.md).

## Aktueller Status

Stand: 2026-12-16 - **Phase 1 (DVD) abgeschlossen**: alle 19 Tasks erledigt (Nachträge: Task_17 CSS-Entschlüsselung, Task_18 nicht lesbare Titel & manuelle Benennung, Task_19 deutsche Titel über Wikidata). **Phase 2 (Blu-ray/UHD)** ist als Task_20-31 angelegt; Task_20 (Erkennung und Fähigkeitsstatus), Task_21 (Playlists lesen), Task_22 (Schlüsselbibliotheken, KEYDB-Abruf), Task_23 (AACS entschlüsseln), Task_24 (BD+), Task_25 (Verschleierung auflösen), Task_26 (Blu-ray-Oberfläche), Task_27 (DVD-Strukturschutz), Task_28 (Prüfmatrix, Diagnose, Kurzhinweis) und Task_29 (MakeMKV als optionales Backend) sowie Task_30 (UHD, experimentell) und Task_31 (Hintergrund-Entschlüsseler) sind erledigt. **Phase 3 (Rettungsmodus für verkratzte Discs)**: Task_32-34 erledigt (Task_34 auf Wunsch des Nutzers vor der Prüfung mit echter verkratzter Disc umgesetzt, Version 0.5.0). **Phase 4 (Bedienkomfort, Nutzernotizen vom 2026-12-03)**: Task_35-40 – Serie/Film erkennen (erledigt), bessere Episodenzuordnung (erledigt), Knöpfe auf „Neue Disc“ (erledigt), Titelauswahl mit Filtern (erledigt), Warteschlange aufräumen (erledigt), Status in der Seitenleiste – alle erledigt (Version unverändert 0.5.0). Task_41 (Erkennung härten: Strukturmodell DVD/Blu-ray, Fassungen/Teile, unlesbare Titel retten, Label-Varianten) erledigt, Version 0.6.0. Nachtrag 0.6.1: vorhandenen Serien-/Filmordner wiederverwenden, Zielordner von Hand, Jahr im Ordnernamen abschaltbar. Nachtrag 0.6.2: Titel in der bevorzugten Sprache, TMDB-Platzhalter („Episode 3“) aus der Ersatzsprache ersetzt, Hinweis auf Titel aus der Ersatzsprache. Nachtrag 0.6.3: `.nfo` und Vorschaubild je Episode in den Einstellungen abschaltbar (Nutzerfeedback). Nachtrag 0.6.4: Gesamtfortschritt zählt nur den laufenden Durchgang, nicht mehr fertige Jobs von früher (Nutzerfeedback). Nachtrag 0.6.5: Restzeit rechnet alle verbleibenden Titel und Jobs hoch statt nur den laufenden Titel (Nutzerfeedback). Nachtrag 0.6.6: Kästchen „Nach Abschluss herunterfahren“ in der Warteschlange, muss jedes Mal neu gesetzt werden (Nutzerwunsch). Nachtrag 0.6.7: Die Oberfläche stürzte bei langen Kodierläufen ab (WebView2 `STATUS_BREAKPOINT`), weil die Warteschlange alle 400 ms samt Metadaten und Titeldetails an die Oberfläche ging; jetzt nur noch die schlanke `Queue::ui_view()` (Nutzerfeedback). Nachtrag 0.6.8 (Nutzerfeedback, Two and a Half Men S12 D1): FFmpegs `dvdvideo` beendete Titel mit führender Füllzelle nach Sekunden ohne Fehler; DVD-Titel werden jetzt auf ihre Länge geprüft, weichen vom Laufwerk automatisch auf die sektorgenaue Kopie aus und bieten sonst „Mit Lücken retten“ an. Titel, die sich nur durch Füllzellen unter 1 s unterscheiden, gelten als doppelt (gewählt bleibt der ohne Füllzelle). Nachtrag 0.6.9 (Nutzerfeedback): Nach der Qualitätswahl hing „In Warteschlange“ 10–20 s, weil `queue_add` auf dem UI-Thread das ganze Archiv nach `.part`-Resten durchsuchte (und dabei Zwischendateien laufender Jobs löschen konnte); Einreihen, Vorschau, Ordnersuche, Laufwerksabfragen und Start-Aufräumen laufen jetzt im Hintergrund, beim Einreihen wird nichts mehr gelöscht. „Erneut“ verwirft unbrauchbare Zwischendateien und liest neu ein, die Speicherplatzprüfung scheitert nicht mehr an einer schon geschriebenen Zieldatei, Aufträge vom Laufwerk gleichen vor dem Lesen das Volume-Label der Disc ab. Offen: eigentliche Navigationsursache (Prüfprotokoll in `docs/testing.md`) und Messung der Lesegeschwindigkeit `dvdvideo` gegen Sektorkopie am echten Laufwerk. Grundlage ist die Recherche in [../docs/bluray.md](../docs/bluray.md). Offene manuelle Prüfungen siehe "Auffälligkeiten & Details".

**Phase 5 (Kopierschutz-Lücken nach DVDFab-Abgleich, Stand 2026-12-16):** Audit in [../AUDIT-kopierschutz.md](../AUDIT-kopierschutz.md). Tasks 42–51 sind **erledigt**, die Recherche dazu steht jeweils in der Task-Datei. Bewusst nicht als Task angelegt: 1:1-Kopieren/Brennen/Kompression auf Rohling, BD-J-Menüs, Player-Region, Cinavia-Erkennung oder -Entfernung (keine offene Detektor-Implementierung, für Kodi/Jellyfin ohne Wirkung), `disc.inf` schreiben (Format nicht öffentlich spezifiziert), VUK-Berechnung per Host-Zertifikat (öffentliche Zertifikate gesperrt, libaacs hat keinen Getter) und AACS-2-Key-Ableitung (libaacs kann AACS2 nicht aus dem MKB rechnen).


**Phase 6 (Abschluss, 2026-12-16):** Task_52 – ISO-Export erledigt: UDF-2.50-Schreiber mit ISO-9660/Joliet/Rock-Ridge-Bridge (`core/src/bluray/udf_write.rs`), Manifest-Art `Iso`, Platzprüfung, Tauri-Command `export_iso`/`cancel_iso`, Knopf „Als ISO sichern“ in der Warteschlange. Geprüft mit eigenem Round-Trip plus `bsdtar`/`7zz`/`hdiutil` auf macOS; Windows-Mount offen (siehe Prüfmatrix). **Version 0.7.0** bündelt Phase 5 und 6 (PR #1) samt Review-Fixes vor dem Merge (Datenverlust bei „Erneut“ auf Backup-Jobs, Backup nur noch vom Laufwerk, UDF-Präfix-Lesen und FIDs über Blockgrenzen, MMC-Offsets im Laufwerksprofil, ISO-Ziel nie ersetzt, ein ISO-Export gleichzeitig). Offen aus dem Review: ein Backup-Ordner je Disc statt je Serie, Backup-Platzschätzung über die ganze Disc, Concat-Demuxer für BDAV mit mehreren Clips, UHD-Statuskarte verdrahten. Tasks 53/54 wurden auf Wunsch des Nutzers verworfen; die Prüfung an echten Discs macht der Nutzer selbst. Die Roadmap ist damit leer. Bewusst nicht geplant: DVD-VR/CPRM-Unterstützung, 3D-MVC-Export, Brennen, Katalog-/Komfortfunktionen.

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
| 20 | Blu-ray erkennen & Fähigkeiten modellieren | erledigt |
| 21 | Blu-ray-Playlists lesen (MPLS) | erledigt |
| 22 | libaacs/libbdplus/KEYDB einrichten | erledigt |
| 23 | AACS entschlüsseln | erledigt |
| 24 | BD+ unterstützen | erledigt |
| 25 | Playlist-Verschleierung auflösen | erledigt |
| 26 | Blu-ray-Oberfläche | erledigt |
| 27 | DVD-Strukturschutz tolerieren | erledigt |
| 28 | Prüfmatrix, Diagnose, Kurzhinweis | erledigt |
| 29 | MakeMKV als optionales Backend | erledigt |
| 30 | UHD (AACS 2.x, HDR) – experimentell | erledigt |
| 31 | Hintergrund-Entschlüsseler erkennen | erledigt |
| 32 | Lesefehler beim Export erkennen (Rettungsmodus 1) | erledigt |
| 33 | Rettungsexport mit Segment-Neustart (Rettungsmodus 2) | erledigt |
| 34 | Sektorgenaue Rettung (Rettungsmodus 3) | erledigt |
| 35 | Serie oder Film erkennen | erledigt |
| 36 | Bessere automatische Episodenzuordnung | erledigt |
| 37 | „Neue Disc“: Hauptweg hervorheben, Direktexport benennen | erledigt |
| 38 | Titelauswahl: Alle/Keine und Filter | erledigt |
| 39 | Warteschlange: Neueste oben, Fertige einklappen, Aufräumen | erledigt |
| 40 | Laufender Auftrag in der Seitenleiste | erledigt |
| 41 | Erkennung weiter härten (Strukturmodell, Fixture-Export, Label-Varianten) | erledigt (offen: Episoden an Kapiteln teilen) |
| 42 | Blu-ray-ISO: Schutzmetadaten aus UDF lesen und vorab prüfen | erledigt |
| 43 | KEYDB-Abgleich: reduzierte Datenbank, Delta-Sync, Lookup nach Disc-ID | erledigt |
| 44 | BD+-Konvertierungstabellen per Disc-ID beschaffen | erledigt |
| 45 | BD+: Generation und Datum aus dem SVM-Header ausweisen | erledigt |
| 46 | AACS-Zustand korrekt ausweisen: MKBv82, Bus Encryption, RDK-Cache | erledigt |
| 47 | 3D-Blu-ray erkennen und als Basis-View kennzeichnen | erledigt |
| 48 | MakeMKV-Backend: vollständiges Disc-Backup (backup --decrypt) | erledigt |
| 49 | BDAV und AVCHD als Quelle | erledigt |
| 50 | DVD-VR (CPRM-Aufnahmen) erkennen und verständlich abweisen | erledigt |
| 51 | UHD-Laufwerksprofil (read-only) und LibreDrive-Zustand korrekt lesen | erledigt |
| 52 | ISO-Export: entschlüsselten Disc-Baum als UDF-Abbild schreiben | erledigt |

Status ist `offen`, `läuft` (Datei trägt das Präfix `RUN_`) oder `erledigt` (Datei liegt in `Archiv/`). Die Tabelle wird beim Archivieren eines Tasks aktualisiert.

## Taskübergreifende Entwicklungsinfos

Globale Informationen, Architekturentscheidungen und Wissen, das für das gesamte Projekt gilt. Wird laufend ergänzt; jeden Eintrag mit dem Task kennzeichnen, aus dem er stammt.

**Im Interview festgelegt (vor Task_01):**
- **Plattform:** nur Windows (10/11, x64).
- **Stack:** Rust-Kern + Tauri (v2) als Desktop-Hülle; Frontend Svelte + TypeScript (Annahme, in Task_01 bestätigen).
- **Video-Werkzeug:** FFmpeg/ffprobe werden als externe Prozesse angesteuert und mitgeliefert (Tauri-Sidecar). Bevorzugt FFmpeg ≥ 7.1 mit `dvdvideo`-Demuxer (libdvdnav/libdvdread) zum Lesen von DVD-Strukturen und `bluray`-Protokoll (libbluray) für Blu-ray; CSS-Entschlüsselung über libdvdcss (statisch bzw. mitgelieferte DLL, Task_17), Blu-ray über libaacs/libbdplus (Task_22 ff.).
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

**Aus Recherche 2026-12-01 (Blu-ray, Grundlage Task_20–31):**
- Blu-ray ist **kein Nicht-Ziel** mehr. Verbindliche Recherche, Recht, Schutzsysteme, Machbarkeit und Stufenplan: `docs/bluray.md`. Architektur: `docs/architecture.md`, Abschnitt „Blu-ray“.
- Der ausgelieferte FFmpeg-Build enthält libbluray und das `bluray:`-Protokoll (`-playlist`, `-angle`, `-chapter`); libaacs/libbdplus sind **nicht** enthalten. FFmpeg entschlüsselt ausschließlich über diese DLLs, nicht selbst.
- DLLs: KnugiHK-Release `0.12.0-0.2.0-20260715` (x64, libgcrypt statisch, LGPL), per `scripts/fetch-bluray.ps1` mit SHA-256 nach `src-tauri/binaries/`; Lizenztexte beiliegen. Kein Bundling über `externalBin`, sondern Ressourcen neben die Exe.
- KEYDB: `scripts/fetch-keydb.ps1` lädt `keydb_eng.zip` von FindVUK (`https://fvonline-db.bplaced.net/fv_download.php?lang=eng`, Fallback `lang=deu`, dann `https://bluray.beandog.org/findvuk`) atomar nach `%APPDATA%\aacs\KEYDB.cfg`. Vorhandene KEYDB wird übernommen. Keine Schlüssel im Repo/Log. Disc-ID = SHA-1 über `AACS/Unit_Key_RO.inf`.
- libaacs sucht unter Windows nur `%APPDATA%\aacs` bzw. `%ProgramData%\aacs`; `AACS_HOME` wirkt in 0.12.0 unter Windows nicht. libbdplus nutzt `%APPDATA%\bdplus` (`vm0`, `convtab`).
- Fähigkeitsstufen: `None`, `MetadataOnly`, `Aacs`, `AacsBdPlus`, `Full`; pro Disc zusätzlich Schlüssel-, BD+- und Verschleierungszustand. Stufe nie überschätzen; fehlender Schlüssel ist kein App-Fehler.
- BD+ liefert ohne VM/Tabellen scheinbar erfolgreiche, aber fehlerhafte Bilder. Deshalb Warnung/Flag `bdplusRisk`, nicht stiller Erfolg.
- Playlist-Verschleierung: `disc.inf` (AnyDVD/Xreveal, `[disc] playlists=…`) hat Vorrang, dann BD-J-Einstieg, dann Heuristik; manueller Override pro Disc-ID in `%APPDATA%\bluray\playlists.json`.
- UHD (AACS 2.x) braucht Unit Keys oder LibreDrive, Bus Encryption ggf. RDK; kein öffentliches AACS2-Host-Zertifikat. AACS v82 ist nicht garantiert. UHD-Standard ist Remux (HDR/DV-Erhalt), nie ohne Speicherplatzprüfung.
- MakeMKV (`makemkvcon --robot info/mkv/backup`) ist optionales Backend (Shareware, kein Bundling); laufende Hintergrund-Entschlüsseler (AnyDVD/Passkey/Xreveal) werden nur erkannt und als Rückfall genutzt.
- Kein eigener Krypto-Code, kein Kernel-/UDF-Treiber, keine BD-J-Laufzeit.
- Rechtlich: legale Privatkopie eigener Discs, gleiche Praxis wie DVDFab/MakeMKV. App und README sagen es kurz; keine Rechtsberatung.
- Testdateien und Fixtures: `docs/testing.md`, Abschnitt Blu-ray. Nichts setzt Laufwerk, Internet, DLLs oder Schlüssel voraus.

**Umsetzung Task_20 (Vorlagen für Folge-Tasks):**
- `source::SourceKind` hat `BlurayFolder { root }` und `BlurayIso { path }`; `source::analyze_source` liefert für beide vorerst `kind = "bluray"`, leere Titelliste und Warnungen (Task_21 füllt Titel).
- `core/src/bluray`: `is_bluray_folder`, `inspect` (AACS/BD+/MKB/Disc-ID), `disc_id`, `iso_markers` (max. 64 MiB, `VIDEO_TS` gewinnt), `find_dll`, `with_bluray_path`, `capability`/`capability_with`. `capability_with` erwartet den **Pfad zur FFmpeg-Exe**, nicht den Ordner.
- `bluray::keydb`: `parse_keydb`, `summarize` (Cache nach Pfad/Größe/mtime), `lookup`, `resolve_keydb_path` (Override → `%APPDATA%` → `%ProgramData%`). Nur Flags, nie Schlüssel.
- `ffmpeg::Capabilities` hat `bluray` (Protokoll `-protocols`) und `bluray_marker` (libbluray im Binary); `bluray_ready()` = beide. `FfmpegStatus.bluray` nutzt `bluray_ready()`.
- Test-ISOs brauchen einen Marker (`common::write_iso_blob(&[…])`), sonst `Unsupported`. Fixture `tests/fixtures/ffmpeg/protocols.txt` gehört zu `-protocols`.
- Neue Abhängigkeit `sha1` (Disc-ID) mit `tests/bundle_config.rs`-Wächter.

**Umsetzung Task_21 (MPLS):**
- `bluray::mpls::parse_mpls` liefert PlayItems (Clip-ID, Codec, Zeiten, Angles, STN-Spuren) und Marken; Fehler als `MplsError` (`Signature`, `Version`, `Empty`, `Limits`, `Truncated`, `Invalid`). Grenzen: 1000 PlayItems, 100 Streams.
- `TitleInput::BlurayTitle { path, playlist }` → `-playlist N`, dann `bluray:<pfad>` (ffmpeg: `-i` davor). `Title.bluray: Option<BlurayTitleInfo>` (Playlist, Angles, PlayItems, Clips, `obfuscated`).
- Analyse liest `BDMV/PLAYLIST/*.mpls` numerisch sortiert, meldet Fortschritt, macht kaputte Dateien zu `unreadable` mit Warnung. Ordner ohne Playlist-Verzeichnis bleiben erfolgreich-leer; leerer `PLAYLIST`-Ordner → `Unsupported`.
- Kein ffprobe im Blu-ray-Zweig; STN-Spuren sind vorläufig, ffprobe ersetzt sie in Task_23.
- Helfer: `common::mpls_blob`, `common::fake_bluray_with_playlists`.

**Umsetzung Task_22 (Schlüssel, KEYDB):**
- `scripts/fetch-bluray.ps1` pinnt Release + SHA-256 (`99d5711a…`), nimmt nur `winx64\`, prüft PE `0x8664`, legt DLLs und vollständige Lizenztexte ab und ruft `aacs_info.exe -v` als Ladeprüfung.
- `scripts/fetch-keydb.ps1` nutzt HTTPS-first (eng, deu), `.part` + `Move-Item`, `.bak`, Retry, `-IfStaleDays`; `beandog` ist 12/2026 offline (HTTP 521) und nur dritter Versuch.
- `bluray::setup` (`SetupPaths`, `keydb_path`, `target_keydb_path`, `ensure_dirs`, `is_stale`, `download_keydb`, `install_keydb`, `keydb_text`) setzt auf `keydb::resolve_keydb_path` auf; `zip` (nur deflate) entpackt, Limit 512 MiB, mindestens eine gültige Zeile. Status `Updated`/`Fresh`/`Failed`, alte Datei übersteht Fehler.
- Command `bluray_keydb_update`; Einstellung `bluray_auto_update` (Standard `false`). `tests/common/http.rs` kann jetzt Binärkörper.
- **Wichtig:** Das echte FindVUK-Format schreibt Disc-IDs als `0x<40 hex>`; `keydb::parse_keydb`/`lookup` akzeptieren mit und ohne Präfix (12/2026: 190.816 Einträge).
- **Wichtig:** Schlüsselwerte stehen ebenfalls mit `0x`-Präfix in der Datei, Unit Keys zusätzlich als `<anzahl>-0x<key>`. Der Parser erkennt `V`- und `U`-Marker; `M`/`I`-Schlüssel sind weder VUK noch Unit Key (Tests in `tests/keydb.rs`).

**Umsetzung Task_23 (AACS):**
- `bluray::aacs::prepare`/`prepare_with` liefern `PreparedDisc { disc_id, state }` mit `DiscKeyState::{Unencrypted, KeyPresent{unit_keys}, KeyMissing, NoKeydb, AacsUnavailable, Corrupt}`. Geprüft werden `AACS/Unit_Key_RO.inf`, die Disc-ID, `libaacs.dll` neben FFmpeg und die KEYDB; Schlüssel werden nie ausgegeben.
- Nullte `Unit_Key_RO.inf` (Disc-ID `ec6afe5df8a1325068b95313f82bd72c09d4f963`) gilt als unverschlüsselt. `Corrupt` nur bei unlesbarer Datei.
- `with_support` setzt den FFmpeg-Ordner über `with_bluray_path` vor `PATH`; `export::input_with_range` nimmt dafür jetzt `ffmpeg` entgegen, gilt für Remux, Staging und Encode/Queue. Blu-ray setzt kein `DVDCSS_METHOD`.
- `probe_bluray_title` wiederholt einen AACS-Fehler genau einmal; `SourceError::BlurayProtected { disc_id, reason }` mit `BlurayProtectionReason` (Texte in `bluray_protected_message`). Ohne lesbaren Titel und mit Playlists endet die Analyse mit diesem Fehler, sonst bleiben unlesbare Titel als Warnung.
- `SourceAnalysis.disc_id`/`needs_key`, `Title.needs_key`, `AnalyzeOptions { keydb }`, `analyze_source_options`; `bluray_status` liefert `last_disc` (`DiscStatus`), gesetzt vom Analyse-Command.
- `drives::classify_read_error`: AACS-/BD+-Marker, „No media“ hat Vorrang (libbluray hängt AACS-Text oft an einen Leerfehler).
- Tests: `tests/bluray_aacs.rs` (10), `tests/keydb.rs` erweitert, `tests/drives.rs`, `tests/bluray_input.rs`; alles ohne Disc/DLL-Inhalt.

**Umsetzung Task_24 (BD+):**
- `bluray::bdplus` erkennt `BDSVM/*.svm` (nur nichtleer), bewertet `vm0` (`Missing`/`Partial`/`Ready`, `Ready` nur mit `BUDA.xml` + nichtleerer `.svm`) und `convtab/*.bin` (`Missing`/`Ready(n)`).
- `state(root, bdplus_dir, dll_present)` → `None`/`NeededButUnavailable`/`VmReady`/`TablesReady`; VM hat Vorrang. `BdPlusMaterial`/`source()` für den Status, `with_support` = `aacs::with_support`.
- `AnalyzeOptions { bdplus_dir, allow_bdplus_risk }` (Default `true`), `Title.bdplus_risk`, `SourceAnalysis.bdplus`. Ohne Material: Warnung + Risiko-Flag; mit `allow_bdplus_risk=false` → `BlurayProtected(BdPlusMissing)`. `MissingKey` gewinnt immer.
- Einstellung `bluray_allow_bdplus_risk` (serde-Default `true`), Command `bluray_bdplus_state`, Statusfelder `bdplusVmState`/`bdplusTableState`.
- `scripts/fetch-bdplus.ps1` (-VmArchive/-TableArchive, SHA-256 optional, `BUDA.xml`/`*.svm`-Prüfung, atomar in Temp, ergänzt ohne Löschen), `tests/bdplus.rs` (11), `tests/bundle_config.rs`.
- **Wichtig:** BD+ ohne Material sieht bei FFmpeg erfolgreich aus, kann aber Bildfehler liefern; das Risiko-Flag muss in GUI/Queue sichtbar bleiben.
- **Wichtig:** `BdPlusState`/`VmState`/`TableState` sind serialisierbar (SourceAnalysis braucht `Deserialize`); Erweiterungen daran ziehen diese Typen mit.

**Umsetzung Task_25 (Verschleierung):**
- `bluray::obfuscation`: `parse_disc_inf`/`read_disc_inf` (tolerant, 1–5 Ziffern), `bdj_hints` (`PlayPL` 0x51 aus `MovieObject.bdmv`, Best effort), `group_playlists` (Laufzeit ±1 s, gegenseitige Überlappung ≥ 50 %, ab 5 verdächtig), `score`, `resolve` (Override > `disc.inf` > BD-J > Heuristik), `apply_verdict`, Overrides in `%APPDATA%\bluray\playlists.json` (atomar, tolerant).
- `Title.obfuscation` (`confirmed`/`suspected`/`alternative`), `Title.bluray.segments`, `SourceAnalysis.obfuscation`, `AnalyzeOptions.overrides_path`, Command `bluray_set_playlist`. Heuristik warnt, bestätigte Quellen nicht; Alternativen bleiben sichtbar und abgewählt.
- MPLS speichert zusätzlich `in_ticks`/`out_ticks`; Segmente landen im Titelmodell. **Wichtig:** Playlist-Overrides hängen an der Disc-ID (SHA-1), nicht am Laufwerksbuchstaben.
- **Wichtig:** `group_playlists` liefert bei genau zwei Titeln auch ein Paar (Schnittfassungs-Vergleich), ab drei Titeln erst ab fünf.
- Tests: `tests/playlist_obfuscation.rs` (14), `tests/bluray_source.rs` (Report/Warnung/`disc.inf`).

**Umsetzung Task_26 (Oberfläche):**
- `types.ts`/`api.ts` spiegeln `BlurayStatus`, `BdPlusState`/`BdPlusMaterial`, KEYDB-Zusammenfassung, `DiscStatus`, `ObfuscationReport`, `Title.bluray`/`obfuscation`/`bdplusRisk`/`needsKey`, `discId`, `mkbVersion`; Wrapper `blurayStatus`, `blurayKeydbUpdate`, `blurayBdplusState`, `bluraySetPlaylist`.
- `BlurayStatus.svelte`: Stufen-Chip, DLL-/KEYDB-/BD+-Zustand, Fremddatei-Kennzeichnung, letzte Disc, Hinweise, Update-Knopf mit Fehleranzeige, Einstellungs-Link. In der Einstellungsseite unter der Blu-ray-Karte eingebunden.
- `NewDisc.svelte`: Blu-ray-Kopf (Art, MKB, BD+, Stufe, Disc-ID), Warnungen, KEYDB-/Einstellungs-Knöpfe; Export gesperrt bei Stufe `none` oder allen Titeln ohne Schlüssel. `SourceAnalysis.mkbVersion` liefert die MKB aus `inspect`.
- `TitleTable.svelte`: Playlist/Segmente/Verdikt, „Merken“ ruft `bluraySetPlaylist` (Feedback „Gemerkt“, Fehler als `alert`), BD+-Risiko mit Tooltip.
- `SettingsForm.svelte`: KEYDB-Pfad/-URL, Auto-Update, Schalter `blurayAllowBdplusRisk`.
- `docs/design.md` um die Zustände ergänzt. Tests: `tests/ui/BlurayStatus.test.ts` (12), `NewDiscBluray.test.ts` (7), `TitleTableBluray.test.ts` (4), `SettingsBluray.test.ts` (4).

**Umsetzung Task_27 (DVD-Strukturschutz):**
- `drives::ReadIssue::StructuralProtection`; Marker ARccOS/PuppetLock/RipGuard, `md5 mismatch` allein oder drei Treffer, `NoMedia`/`CopyProtected` behalten Vorrang. `has_structural_markers` liefert das Signal getrennt von der Einordnung.
- `dvd::DvdRetry::{Default,Css,FaultTolerant}` + `FAULT_TOLERANT_ARGS` (`-err_detect ignore_err -fflags +discardcorrupt`); die fehlertolerante Stufe kommt nach `key`/`title`.
- `Title.structural_risk`, `SourceAnalysis.structural_protection`, `SourceError::StructuralProtection`; Warnung pro betroffenem Titel, komplett unlesbar → Fehler mit Strukturschutztext. Export/Staging/Encoding setzen die Toleranz nur bei `structural_risk` und stets vor `-i` (auch vor `-ss`).
- GUI: Kopfzeile zeigt „Strukturschutz“ samt Lücken-Hinweis. Tests: `tests/dvd_structural.rs` (6), `tests/drives.rs` (+4), `tests/unreadable_titles.rs` (+1), `tests/ui/NewDiscBluray.test.ts` (+1).
- **Wichtig:** Fehlertoleranz kann Bildfehler schreiben; nie pauschal setzen, sonst leidet die normale Ausgabe. Einzelne Kratzer bleiben `Unreadable`.

**Umsetzung Task_28 (Prüfmatrix, Diagnose, Kurzhinweis):**
- `bluray::diagnostics` (`DiagnosticInput` mit eigenen Pfaden, `collect`, `Diagnostics::to_text`) liefert Versionen, DLL-SHA-256/Größe, KEYDB-Zähler/Alter, BD+-Material, Laufwerk, Disc-Fakten und Strukturschutz. `anonymize` ersetzt `%APPDATA%`, `%USER%` und den gemeinsamen Pfadanfang durch `%ROOT%`; Disc-IDs bleiben.
- Command `bluray_diagnostics(anonymize)` schreibt zusätzlich `%APPDATA%\diagnostics.txt`; Knopf „Diagnose kopieren“ mit Anonymisieren-Schalter in `BlurayStatus`.
- `scripts/bluray-diagnostics.ps1` sammelt dieselben Fakten für startunfähige Fälle; `tests/bundle_config.rs` prüft die Marker.
- Einmaliger, wegklickbarer Kopier-Hinweis in `NewDisc` (`bluray_legal_ack`, „Verstanden“ speichert); in den Einstellungen per „Kopier-Hinweis erneut zeigen“ zurücksetzbar.
- Vorlage `docs/bluray-verification.md` (20 Discs, Sichtprüfung 2 Minuten, Abnahmekriterien). Tests: `tests/bluray_diagnostics.rs` (9), `tests/settings.rs` (+1), `tests/bundle_config.rs` (+2), `tests/ui/BlurayStatus.test.ts` (+2), `tests/ui/NewDiscBluray.test.ts` (+2).
- **Wichtig:** Bericht enthält bewusst keine Schlüssel; 32-Hex-Test in `tests/bluray_diagnostics.rs` schützt davor. Neue Felder in `DiagnosticInput` immer ohne Schlüssel ergänzen.

**Umsetzung Task_29 (MakeMKV optional):**
- `bluray::makemkv`: `find`/`find_from_env`, `version`, `license_state`, toleranter `--robot`-Parser (`DRV`/`TINFO`/`CINFO`/`PRGV`/`MSG`, `"`-Escaping, `,`/`;`), `drive_index`, `parse_duration`, `parse_size`, `titles`; Info-Command `--robot --messages=… info disc:<n>`.
- `TitleInput::MakeMkvTitle { exe, disc_index, title_id }` (serialisierbar, damit Queue-Neustarts funktionieren); `MakemkvTitleInfo` (Name, Größe, Quelle) im Titel. MakeMKV legt Titel über `mkv disc:<n> <t> <ziel.part>` an, Fortschritt aus `PRGV`/`max`.
- Backend `bluray_backend` (`auto`/`libbluray`/`makemkv`); `auto` nutzt MakeMKV nur bei fehlendem Schlüssel/BD+-Material oder komplett unlesbarer Disc und warnt mit Grund. ISO bleibt beim freien Weg.
- `.part`-Handling wie FFmpeg (Umbenennen bei Erfolg, Löschen bei Fehler/Abbruch); Range wird nach dem Rippen per FFmpeg geschnitten. Lizenz, Pfad und Version in Statuskarte und Diagnose.
- Tests: `tests/makemkv.rs` (11), `tests/makemkv_export.rs` (7), `tests/ui/SettingsBluray.test.ts` (+1), `tests/bluray_diagnostics.rs` (+2). Keine Move-Funktion im Modul: `disc:`-Index wird immer über den Laufwerksbuchstaben aufgelöst.
- **Wichtig:** MakeMKV ist nicht installiert auf dem Entwicklungsrechner - Handprotokoll steht aus. `backup --decrypt` gibt es noch nicht; komprimierte Profile rippen erst und kodieren dann aus der Datei.

**Umsetzung Task_30 (UHD, experimentell):**
- `bluray::uhd`: `is_uhd` (BDMV + `Content000.cer` oder nichtleeres `Unit_Key_RO.inf` mit 64-Byte-Sätzen oder MKB ≥ `0x40`; genulltes File allein zählt nicht), `inspect_with`, `hdr_of` (ffprobe `color_transfer`/`side_data_list`), `libredrive_state` aus `MSG`, `v82_hint`.
- `UhdInfo { mkb_version, bus_encryption_risk, unit_keys_known, bus_encryption_enabled, read_data_key_cached, bus_encryption_capable, libredrive, hdr }` in `SourceAnalysis.uhd`; `BlurayLevel::Uhd` nur mit LibreDrive oder Unit Key (`level_with`), `VideoInfo.hdr`.
- `auto` nimmt bei UHD MakeMKV, sobald vorhanden; sonst Unit Keys über libbluray; ohne beides `BlurayProtected(BusEncryption)`. ISO bleibt beim freien Weg (MakeMKV öffnet keine Images).
- Encode mit HEVC und ≥ 3840×2160 setzt `p010le`, `main10`, BT.2020/smpte2084; `uhd_warnings` warnt bei Dolby Vision/HDR10+; Remux-Schätzung 2,2-fach (Queue prüft `check_space`).
- Tests: `tests/uhd.rs` (9), `tests/uhd_encode.rs` (6), `tests/bluray_capability.rs` (+1), `tests/ui/NewDiscBluray.test.ts` (+1).
- **Wichtig:** `fake_bluray_dir` trägt jetzt MKB `0x30`, damit einfache BD-Fixtures nicht versehentlich als UHD gelten. UHD braucht immer einen echten Marker, nie nur eine Dateigröße.

**Umsetzung Task_31 (Hintergrund-Entschlüsseler):**
- `bluray::decrypter`: `parse_tasklist` (CSV, case-insensitiv, exakt `anydvd.exe`, Präfixe `passkey`/`xreveal`/`dvdfab`), `running` über `tasklist /fo csv /nh`, Fehler → leer, `DecrypterKind::label`.
- `BlurayStatus.decrypters` + Hinweis (`with_decrypters`), `DiscStatus.disc_inf`; `bluray_status` und Analyse-Command füllen beides, die Statuskarte zeigt die Programme, die Titeltabelle einen Chip „Transparent“.
- `TitleInput::BluraySegments` erzeugt `concat:`; bei `|` im Pfad eine `plattenbau.concat.txt` im Segmentordner mit `-f concat -safe 0 -i`.
- Rückfall nur bei aktivem Entschlüsseler, `MissingKey`, lesbarem ersten Segment und vollständig lesbaren Segmenten; Kapitel entfallen mit Warnung, `Title.transparent` markiert es. Ein defektes Segment verwirft den Rückfall.
- Tests: `tests/decrypter.rs` (9), `tests/bluray_transparent.rs` (7), `tests/ui/BlurayStatus.test.ts` (+2), `tests/ui/NewDiscBluray.test.ts` (+2), `tests/ui/TitleTableBluray.test.ts` (+1).
- **Wichtig:** Windows erlaubt kein `|` im Dateinamen; der Listendatei-Weg ist trotzdem getestet und bleibt für andere Pfade bereit. Der Rückfall hilft nicht gegen UHD-Bus Encryption.

**Umsetzung Task_34 (sektorgenaue Rettung):**
- `rescue::sectors::{SectorSource, rescue_sectors}` (ddrescue-artig, Mapfile `<abbild>.map.json`, Zeitlimit, Abbruch fortsetzbar), `rescue::bluray` (Units à 6144 Byte, Null-Units), `dvd::ifo` (Zellen eines Titels), `dvd::css::DvdTitleSource` (libdvdcss zur Laufzeit geladen).
- `Job.rescue_sectors` + `Queue::retry_rescue_sectors`, Command `queue_retry_rescue_sectors`, Knopf „Sektorgenau retten“. Der Executor kopiert den Titel nach `job-<id>/item-<n>.vob|.bd`, exportiert/liest dann wie gewohnt und löscht die Kopie.
- Neue Eingabeart `TitleInput::RescuedVob { path, ids }` und `Title.stream_ids`: Spuren einer geretteten VOB werden über MPEG-Stream-IDs gewählt (`-map 0:i:0x80?`). **Wichtig:** Neue Felder an `Title` immer mit `#[serde(default)]` und in `Title::empty`/`from_probe` setzen – Tests bauen Titel nur über `Title::empty`.

**Umsetzung Task_35 (Serie oder Film):**
- `matching::guess_kind(titles, label) -> KindGuess { kind, confidence, reason }`: Short/Duplicate/PlayAll-Titel und unter 2 min zählen nicht, ein unmarkierter Titel ≈ Summe anderer (Play all) auch nicht. Ein Titel ≥ 70 min + nur Kürzeres → Film (0,85); mehrere 15–70-min-Titel → Serie; Staffel im Disc-Namen → Serie (0,9); zwei lange Titel → unsicher.
- Frontend `src/lib/mediaKind.ts` (`CONFIDENT_KIND`, `sortHits`, `kindMismatch`); `Match.svelte` fragt bei Widerspruch nach statt still zu übernehmen.
- Tests: `tests/media_kind.rs` (10), `tests/ui/mediaKind.test.ts` (2), `tests/ui/MatchKind.test.ts` (4).

**Umsetzung Task_36 (Episodenzuordnung als Alignment):**
- `propose_series_with_unreadable` zerlegt die Disc in Tokens (Titel, feste Extras/Play all, unlesbare Titel mit/ohne Episodenplatz) und richtet sie per DP an den Episoden aus (`align`); ohne Laufzeiten bleibt die reine Reihenfolge (`sequential`). Kostenkonstanten oben in `matching.rs` (`SKIP_TITLE_COST`, `SKIP_EPISODE_COST`, `MULTI_COST`) mit Begründung.
- Titel nach übersprungenen Episoden: Konfidenz höchstens 0,6 („bitte prüfen“). Play-all braucht ≥ 3 Teile, damit eine Doppelfolge neben zwei Einzelfolgen Doppelfolge bleibt.
- Tests: `tests/matching.rs` +7 (alle alten unverändert grün).

**Umsetzung Task_37 (Knöpfe auf „Neue Disc“):** Fußleiste getauscht: links `.secondary .raw` „Rohmaterial exportieren (n)“ + Unterzeile, rechts `.primary` „Weiter: Serie oder Film erkennen“. **Wichtig:** Ältere Tests suchen den Direktexport mit `/Verlustfrei exportieren/` – die Unterzeile hält diesen Text im zugänglichen Namen; beim Umformulieren beachten. Tests: `tests/ui/NewDiscButtons.test.ts` (4).

**Umsetzung Task_38 (Titelauswahl und Filter):** `src/lib/titleFilter.ts` (`applyFilter`, `hiddenSelected`, `filterActive`, `NO_FILTER`), `TitleTable` mit bindbarem `filter`, Zustand in `session.titleFilter` (bleibt auch bei neuer Disc). **Wichtig:** Filter sind Knöpfe mit `aria-pressed`, keine Checkboxen – ältere Tests greifen über `getAllByRole("checkbox")[0]` auf die erste Titel-Checkbox zu. Tests: `tests/ui/titleFilter.test.ts` (6), `tests/ui/TitleTableFilter.svelte.test.ts` (4), `NewDiscButtons.test.ts` (+1).

**Umsetzung Task_39 (Warteschlange aufräumen):** `Queue::remove_finished` (nur `Done`; Fehler/Abgebrochen bleiben für „Erneut“), Command `queue_remove_finished` löscht zusätzlich die Arbeitsordner der Aufträge (`remove_job_work`), nie Archivdateien. Frontend: `displayOrder` (neueste oben, Anzeige-only), `isCollapsed`, `QueueView` mit `SvelteSet` für aufgeklappte Aufträge, Prop `onRemoveFinished`. **Wichtig:** In der umgedrehten Anzeige ruft „nach oben“ `onMove(id, +1)`. Tests: `tests/queue_model.rs` +2, `tests/ui/QueueTidy.test.ts` (6), `tests/ui/QueuePageTidy.test.ts` (1).

**Umsetzung Task_40 (Seitenleiste):** `activitySummary(queue)` in `src/lib/queue.ts` (nur `reading`/`encoding` gelten als Aktivität, Prozent = Mittel der laufenden, `waiting`+`staged` als wartend); `Sidebar` abonniert `queue-changed` app-weit und zeigt den Block unter „Warteschlange“. `QueuePage` abonniert weiterhin selbst (doppelt, harmlos). Tests: `tests/ui/queueActivity.test.ts` (4), `tests/ui/Sidebar.test.ts` (3).
- **Offen (manuell) Phase 4:** Seitenleisten-Balken beim Seitenwechsel, Warteschlange aufräumen nach App-Neustart, Filterleiste und Knöpfe in hell/dunkel in der laufenden App ansehen.

**Nachtrag Erkennung (echte Disc, nach Task_40):** `source::flag_titles_with_structure` + `dvd::ifo::disc_structure` (IFO-Zellen entscheiden über Duplikat/Play-All), „YR“/„YEAR“ als Staffel im Label, `matching::runtime_scale` (Sendeplatz-Laufzeiten), `estimate_start_episode` ohne Extras, Replay-Test `tests/disc_fixtures.rs` mit echter Fixture. Konzept für weitere Härtung (Fable-5.2-Subagent) in Task_41.

**Umsetzung Task_42 (ISO-UDF):** `bluray::udf::UdfImage` (read-only, 2048-B-Blöcke) + `bluray::inspect_iso`; `aacs::prepare_for_id`/`prepare_iso`, `bdplus::state_known`, `uhd::inspect_iso_resolved`; ISO-Zweig in `source/mod.rs` prüft jetzt Disc-ID/Key/BD+/UHD wie ein Ordner. Testhelfer `tests/common/udf.rs`; Tests `tests/bluray_udf.rs` (11) und `tests/bluray_iso_udf.rs` (4). Details und Stolpersteine in `Archiv/Task_42.md`.

**Umsetzung Task_43 (KEYDB reduced/Delta):** `bluray::fvonline` (Fetch mit manueller Redirect-Behandlung, Header `FVDB_ChangeDate_ISO`, ZIP-Einordnung am Namen, `merge_delta`/`lookup_line`) und `setup::sync_keydb_reduced` (Cache `fvonline_reduced.cfg`, Zustand `fvonline.json`, Merge in die KEYDB); `bluray_keydb_update` nutzt das bei der FindVUK-URL. Tests: `tests/fvonline.rs` (5).

**Umsetzung Task_44 (BD+-Tabelle per Disc-ID):** `fvonline::fetch_bdplus_table` (`fv_bdplus.php?discid=`, Namens-/Größenprüfung), `bdplus::install_table` (atomar, überschreibt nicht), Command `bluray_bdplus_fetch`, Knopf in `NewDisc.svelte`. Tests: `tests/bdplus_table.rs` (4), UI-Test in `NewDiscBluray.test.ts`.

**Umsetzung Task_45 (BD+-Generation):** `bdplus::BdPlusCode`/`read_code`/`generation_note` (SVM-Header-Datum → Gen 0–16 nach libbdplus-Tabelle, Gen 12 nicht erreichbar, „Gen 16 oder neuer“ nach 2013-04-30), Felder in `BlurayDiscInfo`/`SourceAnalysis`/`diagnostics::DiscInfo`, Warnung ab Gen 4, Anzeige in `NewDisc.svelte`. Tests: `tests/bdplus.rs` (+2), UI-Test.

**Umsetzung Task_46 (AACS-Zustand):** `bluray::AacsVersion` (AACS 1 / 2.0 / 2.1 aus dem MKB-Typ), `MkbHeader.aacs_version`, `ContentCert`/`content_cert` (BEE = Byte 1 Bit 7), `UhdInfo.mkb_version` statt `aacs_version`, neue Felder `bus_encryption_enabled`/`read_data_key_cached`/`bus_encryption_capable`, `uhd::bus_risk` (Unit Keys heben BEE nicht auf; ohne Zertifikat alte Regel), Gate `bus_encryption_risk || (keine Unit Keys && kein LibreDrive)`, `setup::rdk_cached`, MKBv82-Hinweis für alle Blu-rays. Tests: `tests/aacs_state.rs` (6); `tests/uhd.rs`, `tests/bluray_capability.rs`, `tests/aacs_real_layout.rs` an die Umbenennung angepasst.

**Umsetzung Task_47 (3D-Erkennung):** `mpls::SubPath`/`Mpls.sub_paths`/`is_3d()` (Subpath-Kopf: u32 Länge ab Record-Start, Typ @5, Flags @6..8 Bit 0 = is_repeat, Sub-Playitem-Anzahl @9; Anzahl steht als u16 im Playlist-Kopf), `bluray::IndexInfo`/`index_info_bytes`/`index_info`, `BlurayDiscInfo.is_3d` (SSIF-Verzeichnis, Index-Flag, irgendein Typ-8-MPLS; für ISO über `list_dir`/`read_file_limited`), `SourceAnalysis.three_d` + Einmal-Warnung, Chip „3D“ in `NewDisc.svelte`, `diagnostics` `3D: ja`. Tests: `tests/bluray_3d.rs` (6), UI-Test; Helfer `tests/common/mod.rs::mpls_bytes_with_subpaths`.

**Umsetzung Task_48 (MakeMKV-Backup):** Core `makemkv::backup_command`/`backup_progress`/`backup_summary`/`looks_like_backup`/`backup`, `queue::check_backup_job`/`check_backup_space`/`Job.backup`/`JobExecutor::backup_disc`, `archive::ManifestKind::Backup`, Tauri `queue_add` mit `backup`, UI-Option in `Output.svelte`. Tests: `tests/makemkv_backup.rs` (11), `tests/queue.rs` (7), `tests/archive.rs` (+1), `tests/ui/OutputBackup.test.ts` (3).

**Umsetzung Task_49 (BDAV/AVCHD):** `core/src/bluray/bdav.rs` (clips, is_encrypted, concat_list, Warntexte), `SourceKind::Bdav`/`Avchd` + Erkennung, Analyse: BDAV-Clipfolge als ein Titel (`TitleInput::BluraySegments`), `SourceError::BdavEncrypted`/`BdavNoClips`, AVCHD-Fallback unter 180 s, MakeMKV-Weg für BDAV bei `backend = makemkv`, UI „BDAV-Aufnahme“/„AVCHD“. Tests: `tests/bdav.rs` (23), `tests/ui/NewDiscBdav.test.ts`.

**Umsetzung Task_50 (DVD-VR):** `SourceKind::DvdVr` + `SourceError::DvdVr` (wortgleicher Text, kein ffprobe/FFmpeg-Aufruf), ISO-Marker `"dvdvr"`, `VIDEO_TS` gewinnt weiterhin (DVD+VR). Tests: `tests/source_detect.rs` (+8). Nur Erkennung – echte Unterstützung bleibt eigenes Vorhaben.

**Umsetzung Task_51 (Laufwerksprofil/LibreDrive):** `LibreDriveState` = Enabled/PossibleNotEnabled/PossiblePatchedFirmware/Unavailable/Unknown mit zeilenweiser Auswertung („Possible, not yet enabled“ und MSG:5032 „LibreDrive possible“ sind nicht mehr „Available“), optional `makemkvcon f -d <id> --info` in `libredrive_events`; `core/src/drive_profile.rs` (ScsiTransport, DriveProfile, read_profile: INQUIRY, Current Profile, 0x010C/0x0108/0x010D; WindowsScsi via IOCTL_SCSI_PASS_THROUGH, sonst None); Diagnose-Abschnitt „Laufwerk“ (`Diagnostics.drive_profile`/`libredrive`), `UhdStatus.svelte` mit drei getrennten Achsen. Tests: `tests/drive_profile.rs` (11), `tests/uhd.rs` (+erweitert), `tests/bluray_diagnostics.rs` (+erweitert), UI-Tests.

**Aus dem Kopierschutz-Audit (2026-12-16, Recherche für Task_42–51):**
- **UDF für Blu-ray-ISOs:** BD-ROM ist UDF 2.50 (2048-B-Sektoren, genau ein Partition Descriptor, Metadata Partition Map). Wurzel, File Entries und Verzeichnisdaten liegen in der virtuellen Metadata-Partition (Map-Index 1), Datei-Extents in der physischen Partition (Index 0); `partition_ref` ist der Map-Index, nicht die PD-Nummer. FE (Tag 261) hat `l_ea`/`l_ad`@168/172, EFE (Tag 266)@208/212, Daten ab 176+`l_ea` bzw. 216+`l_ea`; `flags & 7` = AD-Typ (0 short, 1 long, 2 extended, 3 embedded); Extent-Länge 30 Bit; Typ-3-Ketten führen zu Allocation Extent Descriptor (Tag 258, ADs ab 24). Endianness: UDF little-endian, AACS/BDMV big-endian. Offsets und Quellen in Task_42.
- **FindVUK-Online-DB:** kein öffentlicher „Disc-ID → VUK“-Endpunkt. `fv_download.php?reduced` (302 mit `FVDB_ChangeDate_ISO`, 8,6 MB ZIP) und `?reduced&deltadate=<YYYYMMDDTHHMMSSZ>` (200 Delta-ZIP oder 204). Redirects nicht automatisch folgen (sonst geht der Header verloren); Delta/Voll am ZIP-Eintragsnamen erkennen (`delta` vs. `keydb.cfg`). Einziger Per-Disc-Endpunkt ist `fv_bdplus.php?discid=` bzw. `?mediakey=` (BD+-Tabelle; 200/400/404/500). Keinen Upload (`fv_upload.php`) einbauen.
- **BD+:** kein Generation-Feld im Header; libbdplus berechnet die Generation aus dem Datum (Jahr BE16@0x0d, Monat@0x0f, Tag@0x10 in `BDSVM/00000.svm`) über die Schwellwerttabelle 2007-06-08 … 2013-04-30 (Gen 1–16, Gen 13 nicht unterscheidbar); danach „Gen 16 oder neuer“. Changelog 0.2.0 nennt nur Gen 1–2 als unterstützt; der Loader warnt ab Gen 4. Konvertierungstabellen findet libbdplus in `%APPDATA%\bdplus\convtab`, wenn der Dateiname mit den 32 Hex des Media Keys beginnt (≥ 36 Zeichen, endet auf `.bin`).
- **AACS:** „AACS v82“ ist **MKBv82** (Version BE32 @8 im Record `10 00 00 0C` der MKB), keine Spezifikationsversion; AACS 1/2.0/2.1 steht im MKB-Typ (`0x00041003` vs. `0x48141003`/`0x48151003`). BEE = Byte 1 Bit 7 von `AACS/Content000.cer`. RDK steht **nicht** in der KEYDB, sondern im libaacs-Keycache `<Cache-Home>/aacs/rdk/<40-Hex-Drive-Cert-Hash>/<Disc-ID>`; Unit Keys heben Bus Encryption nicht auf. Kein öffentlicher libaacs-Getter für Host-Zertifikat-Status (`aacs_open_device` −5 ist mehrdeutig); HRL/DRL sind gecachte Sperrlisten. libaacs kann den Media Key bei AACS2 nicht aus dem MKB rechnen; AACS 2.1/FMTS nur über MakeMKV.
- **3D/MVC:** FFmpeg 9.1 hat keinen MVC-Decoder (Patch vom 25.08.2026 nicht gemergt); `bluray:` liefert still die Basis-View. Erkennung: `BDMV/STREAM/SSIF`, MPLS-Subpath Typ 8, `index.bdmv`-AppInfo (Byte 40: u32 Länge, Bit 6 `initial_output_mode_preference`, Bit 5 `content_exist_flag`). MakeMKV exportiert Basis- und MVC-View als zwei Videospuren.
- **BDAV/AVCHD/DVD-VR:** BDAV (`BDAV/`, rpls/vpls) kann libbluray nicht, AACS-recordable (`AACS_av/Unit_Key_RW.inf`) libaacs nicht; FFmpeg `mpegts` liest 192-Byte-Packets, `bluray:` filtert Titel < 180 s. AVCHD nutzt BDMV (8.3-Namen; libbluray ≥ 1.0). DVD-VR (`DVD_RTAV/VR_MANGR.IFO`) bräuchte libdvdread ≥ 7.1 + libdvdcss ≥ 1.6 (GPL-DLL), CPRM nur am Laufwerk, keine öffentliche Spezifikation, keine Fixtures.
- **LibreDrive/SDF:** LibreDrive ist RAM-Mikrocode aus MakeMKVs SDF, kein Standard-Laufwerkszustand; ohne MakeMKV `Unknown`. Frei lesbar: INQUIRY, Feature 0x010C/0x0108/0x010D (AACS-Version=`buf[7+8]`, Bus-Encryption-Support=`buf[4+8] & 2`, AACS active=`buf[2+8] & 1`, AGID=`buf[6+8] & 0xf`). SDF nicht selbst parsen, nichts flashen.
- **Cinavia:** keine offene Detektor-/Entfernungsimplementierung (Verance lizenziert Detektoren); für Kodi/Jellyfin ohne Wirkung → kein Task, nur Doku.
- **Bekannte Doku-/Code-Korrekturen für Task_46:** `docs/bluray.md` behauptet „RDK-Caching in KEYDB/libaacs“; `UhdInfo.aacs_version` ist die MKB-Version; `bus_encryption_risk = !unit_keys_known` ist fachlich falsch.

## Auffälligkeiten & Details

- **Kopierschutz-Audit 2026-12-16 (vor Task_42):** [../AUDIT-kopierschutz.md](../AUDIT-kopierschutz.md) listet Ist-Stand und Lücken gegenüber DVDFab; Task_42–51 sind daraus abgeleitet. Die Blu-ray-Prüfmatrix ist weiter leer; Phase 5 braucht für die Abnahme eigener Discs zusätzlich: 3D-Blu-ray, AVCHD-DVD, BD-RE/BDAV (unverschlüsselt und AACS-recordable), DVD-VR (unverschlüsselt und CPRM), MKBv82-Blu-ray, UHD mit BEE/BEC.
- **Offen (manuell):** Installer auf frischem System (VM/zweiter Rechner) installieren und deinstallieren.
- **Offen (manuell):** Blu-ray-Weg mit einer echten Disc prüfen (Ordner/Laufwerk und ISO): Titel, Kapitel, Sprachen, Export. Playlist-Parser, MKB-/UHD-Erkennung, ISO-Titelliste und Kapitel-Export sind seit 0.3.0 gegen das echte Dateiformat bzw. das libbluray/FFmpeg im Sidecar getestet, aber noch nie gegen eine gekaufte Disc. MakeMKV-Export (Zielordner, Fortschritt, Fehlertexte) ist ohne installiertes MakeMKV nur gegen dessen dokumentiertes Verhalten getestet.
- **Offen (manuell):** Windows-Benachrichtigung und Auto-Auswerfen im echten Betrieb beobachten.
- **Offen (manuell):** Qualitätsstufen mit einer echten DVD-Episode prüfen (CRF/CQ-Startwerte ggf. anpassen).
- **Offen (manuell):** Noch kein echter TMDB-API-Schlüssel – Live-Test der Metadaten ausstehend (`PLATTENBAU_TMDB_KEY` setzen).
- **Geprüft (2026-12-03, 0.4.1):** Echte CSS-DVD („Two and a Half Men“, Staffel 1 Disc 1) über ein USB-Laufwerk (ASUS SBW-06D5H-U): Analyse 17 Titel in 86 s (Titel 9 = leerer Platzhalter, zu Recht ausgegraut), verlustfreier Export einer Episode (975 MB, volle Länge, 2 Tonspuren, 12 Untertitel, fehlerfrei dekodierbar; ca. 1,4-fach, Grenze des Laufwerks), Warteschlange Einlesen → H.265 (NVENC, deinterlaced) mit leerem Arbeitsordner danach. Laufwerksfunktionen der Oberfläche (Auto-Auswerfen, Benachrichtigung) weiter offen; Blu-ray mit echter Disc weiter offen.
- **Behoben in 0.4.1:** „Die Zielfestplatte ist voll“ trotz leerer 6-TB-Platte – voll war der Arbeitsordner auf C: (Einlesen vor dem Kodieren), und Reste abgebrochener Aufträge blieben dort liegen. Jetzt: Meldung nennt den wirklich vollen Ordner, Arbeitsordner wandert bei mehr Platz neben das Archiv (`.plattenbau-arbeit`), Reste werden aufgeräumt (`docs/architecture.md`, Arbeitsordner).

- **Offen (manuell):** Blu-ray-Prüfmatrix (Task_28, Vorlage in `docs/bluray-verification.md`) mit mindestens 20 eigenen Discs, davon BD+ und verschleierte; der Entwicklungsrechner hat **kein optisches Laufwerk**.
- **Offen (manuell):** UHD mit LibreDrive-fähigem Laufwerk, Firmware-Flash/`SDF.bin`, HDR-Gerät; AACS-v82-Discs gezielt testen.
- **Offen (manuell):** BD+-VM-Dateien und Konvertierungstabellen beschaffen und Lizenzlage prüfen; ohne Material bleibt BD+ eine Warnung.
- **Offen (manuell):** MakeMKV-Handprotokoll (Task_29): installieren, Lizenz-/Trial-Zustand, `auto`-Ausweichweg, erzwungenes Backend, Ripp-Abbruch, Deinstallation; MakeMKV ist auf dem Entwicklungsrechner nicht installiert.
- **Offen (manuell):** UHD-Handprotokoll (Task_30): LibreDrive-Laufwerk/Firmware/SDF, Bus-Encryption-Disc, Unit-Key-ISO, AACS-v82-Disc, HDR-Wiedergabe, Platzabbruch, Nicht-LibreDrive-Laufwerk; ohne Laufwerk nur vorbereitet.
- **Offen (manuell):** Entschlüsseler-Handprotokoll (Task_31): Xreveal/Passkey starten, Disc ohne KEYDB, Hinweis und transparenter Export, Kapitel/Laufzeit prüfen, Prozess beenden; kein solches Programm auf dem Entwicklungsrechner.

- **Geprüft (2026-12-03, Lesetest ohne Rippen):** Two and a Half Men S1 D1 – zuerst falsch (Titel 6 als Duplikat, Play-All als „Folgen 1–4“, „YR1“ nicht erkannt, TVmaze-Laufzeit 30 min statt 21). Nach den Korrekturen: Titel 1 Play-All, Titel 3–8 = S01E01–E06, Titel 10 Extra, Serie 0,9. Liegt als Fixture in `tests/fixtures/discs/`.
- **Offen (manuell):** Ein Spielfilm landet im Filmordner (Task_35).
- **Hinweis Build:** `LNK1201` (PDB schreiben) tritt sporadisch auf; die betroffene `target/debug/deps/<name>-*.pdb` löschen und neu bauen.
- **Offen (manuell):** Sektorgenaue Rettung (Task_34) mit echter verkratzter DVD und Blu-ray: Stream-ID-Mapping gegen den echten `dvdvideo`-Demuxer, Fortsetzen nach Abbruch, Zeitlimit (Protokoll in `Archiv/Task_34.md`).

Dinge, die global noch zu beachten sind: Besonderheiten, bekannte Einschränkungen, kleinere Details. Wird laufend ergänzt.

- **Kopierschutz:** Kommerzielle DVDs (auch Doctor Who) sind meist CSS-geschützt. Plattenbau entschlüsselt sie mit libdvdcss: Standardverfahren, bei Fehlschlag automatisch `DVDCSS_METHOD=key` und dann `title`; ein einzelner unlesbarer Titel bricht die Analyse nicht ab. Bleibt alles unlesbar, kommt eine verständliche Meldung. libdvdcss steckt statisch im ausgelieferten FFmpeg und liegt zusätzlich als `libdvdcss-2.dll` bei. Blu-ray: AACS über KEYDB-VUK, BD+ über VM/Tabellen; fehlende Schlüssel/Material werden erklärt. Legale Privatkopien eigener Discs, wie DVDFab - siehe `docs/bluray.md`. DVD-Strukturschutz läuft erst nach `key`/`title` fehlertolerant und markiert den Titel.
- **Blu-ray-Abdeckung:** KEYDB hatte Mitte 2025 rund 164.000 Einträge, nicht alle mit VUK; neue Discs können fehlen. Ohne VUK hilft nur ein ungesperrtes Host-Zertifikat mit passendem Laufwerk, KEYDB-Nachzug oder ein anderes Backend. Kein Anspruch auf Vollständigkeit.
- **UHD:** kein öffentliches AACS2-Host-Zertifikat; Bus Encryption braucht LibreDrive oder RDK. „Offizielle“ Laufwerke müssen oft geflasht werden (MT1959, z. B. BU40N 1.03MK, `SDF.bin`). AACS v82 ist nicht garantiert; UHD bleibt experimentell.
- **Cinavia, BD-J, Region:** Cinavia ist ein Audio-Wasserzeichen und wird nicht entfernt (Jellyfin/Kodi unberührt). BD-J-Menüs werden nicht ausgeführt. Regionscodes prüfen libaacs/libdvdcss beim Rippen nicht.
- **Blu-ray-Größen:** 25–100 GB je Titel; ohne Staging und Speicherplatzprüfung (Faktor ≥ 2,2) nicht komprimieren.
- **DVD-Reihenfolge ≠ Ausstrahlungsreihenfolge:** Episoden können auf Discs anders sortiert, mehrfach in einem Titel oder über Discs verteilt sein. Doctor Who ist der Härtetest: klassische Serie (1963) und neue Serie (2005) sind getrennte Einträge, viele mehrteilige Geschichten.
- **Gute Testfälle:** Doctor Who (2005), Doctor Who (1963), mindestens ein Film.
- **MP4 + DVD-Untertitel:** MP4 kann keine VobSub-Bilduntertitel aufnehmen – bei MP4-Ausgabe muss die GUI das klar anzeigen.
- **PAL/Interlacing:** DVDs sind meist interlaced (576i/25); bei komprimierter Ausgabe muss deinterlaced werden, beim Remux nicht.
- **Projekt-Setup** (Git, `.gitignore`, `docs/`, Root-`AGENTS.md`, Werkzeugkonfiguration) wurde nach der Roadmap mit `project-init` erledigt. Projektweite Regeln stehen in der Root-`AGENTS.md` und in `docs/`; das Oberflächen-Design in `docs/design.md`.
