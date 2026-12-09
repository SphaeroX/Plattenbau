# Tech-Stack und Architektur

> Wann lesen: vor Strukturänderungen, neuen Komponenten, neuen Abhängigkeiten.

## Tech-Stack

- Sprache/Runtime: Rust stable (Pin über `rust-toolchain.toml`, Target `x86_64-pc-windows-msvc`), Edition 2024.
- Desktop-Hülle: Tauri v2 (WebView2 unter Windows).
- Frontend: Svelte + TypeScript, gebaut mit Vite; Node ≥ 26, Paketmanager npm.
- Video: FFmpeg/ffprobe als externe Prozesse (Tauri-Sidecar, `externalBin`). Ziel: FFmpeg ≥ 7.1 mit `dvdvideo`-Demuxer (libdvdnav/libdvdread) und `bluray`-Protokoll (libbluray). CSS-Entschlüsselung über libdvdcss (statisch im Build bzw. `libdvdcss-2.dll` als Sidecar); Blu-ray über libaacs/libbdplus (LGPL, optionale DLLs) und eine externe KEYDB. Hintergrund und Stufenplan: `docs/bluray.md`.
- Metadaten: TMDB (Hauptquelle), TVmaze (Fallback, ohne Key, nur Englisch), Wikidata (ohne Key: übersetzt englische TVmaze-Serien- und Episodentitel in die Metadatensprache, Zuordnung über den englischen Titel), Fanart.tv (optional). Kein kostenpflichtiger Dienst.
- Titelsprache: zuerst die Metadatensprache (Einstellung „Sprache“), sonst die Ersatzsprache. TMDB-Platzhalter wie „Episode 3“/„Folge 3“ (`metadata::is_placeholder_title`) gelten als fehlender Titel. `MetadataProvider::localized_season` meldet Folgen mit Titel aus der Ersatzsprache; `SeasonOutcome.fallback_titles` sammelt sie samt unübersetzten TVmaze-Titeln (nicht, wenn Wikidata die Folge kennt), `SeriesOutcome.title_fallback` markiert einen englischen TVmaze-Serientitel. Die Zuordnung zeigt dazu einen kurzen Hinweis.
- Datenhaltung: lokal im App-Datenordner (Einstellungen, Metadaten-Cache, Warteschlange); das Archiv selbst sind Dateien auf dem Ziel-Laufwerk.

## Architektur

- **Core-Library** (`plattenbau-core`): gesamte Fachlogik – Quellanalyse, Metadaten-Provider, Episodenzuordnung, Benennung, NFO, Befehlsaufbau für FFmpeg, Warteschlange. Keine Abhängigkeit zu Tauri.
- **Tauri-App** (`src-tauri/`): dünne Schicht aus Commands und Events, die den Core aufruft. Keine Fachlogik. Commands, die Prozesse starten, Dateien durchsuchen oder das Netz nutzen (`ffmpeg_status`, `bluray_status`, `bluray_diagnostics`, `bluray_keydb_update`, Analyse, Export), sind `async` und lagern die Arbeit in einen Blocking-Task aus (`blocking`/`spawn_blocking`). Tauri führt Commands ohne `async` auf dem Haupt-Thread aus, das Fenster friert sonst ein; `tests/tauri_commands.rs` prüft das.
- **Frontend** (`src/`): Svelte-Oberfläche, spricht nur über Tauri-Commands/Events mit dem Kern.
- **Grenzen hinter Traits:** externe Prozesse (FFmpeg), HTTP (Metadaten-Provider), Laufwerke/Windows-APIs, Dateisystem-Abfragen (freier Speicher). Grund: Tests laufen ohne Internet, Laufwerk und echte FFmpeg-Seiteneffekte.
- **Reine Funktionen bevorzugen** für Befehlsaufbau, Parser, Zuordnung und Benennung – dort liegt das meiste Risiko, und so ist es direkt testbar.
- **Blu-ray-Schicht** in `plattenbau_core::bluray`: Erkennung, MPLS-Parser, Fähigkeits-/KEYDB-Modell, `setup` (Pfade, KEYDB-Abruf), BD+-Zustand, Playlist-Verschleierung, optionale Backends. Entschlüsselung läuft ausschließlich über FFmpegs `bluray:`-Protokoll und libaacs/libbdplus; kein eigener Krypto-Code und keine Tauri-Fachlogik. Die Fähigkeitsstufe wird nie schöngeredet; pro Disc wird vorab geprüft, ob ein VUK/Unit-Key bekannt ist.
- Die Projektwurzel ist ein Cargo-Paket (Workspace-Root), damit Integrationstests in `tests/` im Hauptverzeichnis liegen.

## Umgebung

- Rust ausschließlich über rustup mit `rust-toolchain.toml`; Komponenten `rustfmt`, `clippy`.
- JavaScript-Abhängigkeiten ausschließlich mit `npm`; `package-lock.json` wird versioniert.
- FFmpeg-Binaries liegen lokal in `src-tauri/binaries/` (ignoriert) bzw. werden per Pfad konfiguriert; nie global voraussetzen.
- `zip` (nur deflate) entpackt die offizielle KEYDB-Ablage; `sha1` bildet die AACS-Disc-ID. Beides klein und ohne C-Abhängigkeit.
- API-Schlüssel nie im Repo; nur lokal (Einstellungen bzw. `.env`, ignoriert).

## Projektstruktur (seit Task_01)

- Root-`Cargo.toml`: Workspace + Paket `plattenbau-core` (Quellen in `core/src/`), Mitglied `src-tauri` (`plattenbau-app`).
- Frontend: Vite + Svelte 5 + TypeScript in `src/` (Einstieg `src/main.ts`, Tokens `src/lib/styles/tokens.css`, Tauri-Aufrufe gebündelt in `src/lib/api.ts`; nur „Nach Abschluss herunterfahren“ hat ein eigenes Modul `src/lib/power.ts`). App-weiter Zustand in `src/lib/session.svelte.ts`; der Warteschlangen-Spiegel `session.queue` wird von der immer sichtbaren Seitenleiste (`Sidebar.svelte`: `queueGet` beim Start + Ereignis `queue-changed`) aktuell gehalten. Beide liefern nur `Queue::ui_view()`: ohne `metadata` und mit Titeln, die nur Nummer, Eingabe und Laufzeit tragen. Tauri stellt jedes Ereignis per `eval` eines Skripts mit der kompletten Nutzlast zu, und während eines Jobs geht die Warteschlange alle 400 ms hinaus. Die volle Warteschlange mit Staffeltexten, Kapiteln und Spuren ließ den WebView2-Renderer bei langen Kodierläufen abstürzen (`STATUS_BREAKPOINT`). Wer neue Felder für die Oberfläche braucht, nimmt sie in `ui_view` auf, nie die ganze `Queue`. `activitySummary` (`src/lib/queue.ts`) fasst ihn für die Seitenleiste zusammen. `src/lib/titleFilter.ts` filtert die Titeltabelle (Zustand `session.titleFilter`) und spiegelt die Play-all-Regel aus `matching`; `src/lib/mediaKind.ts` spiegelt `CONFIDENT_KIND`.
- Schriften lokal über `@fontsource/*` (kein Google-Fonts-Abruf zur Laufzeit).
- FFmpeg 9.1 (gyan.dev release-full, GPL v3, mit libdvdnav/libdvdread und statischem libdvdcss) als Tauri-Sidecar `src-tauri/binaries/ffmpeg-x86_64-pc-windows-msvc.exe` bzw. `ffprobe-…`; beschafft per `scripts/fetch-ffmpeg.ps1` (prüft SHA-256). Zusätzlich `libdvdcss-2.dll` (GPL-2.0+, MSYS2-Paket, ebenfalls per Prüfsumme) als Resource neben die App-Exe für fremde FFmpeg-Builds ohne statische Einbindung. Suche: Einstellung → `PLATTENBAU_FFMPEG_DIR` → Ordner der .exe (+ `binaries/`).
- `.taurignore` verhindert, dass `tauri dev` bei Änderungen außerhalb der Rust-Quellen neu baut (die Wurzel ist ein Cargo-Paket).
- TypeScript 6 (nicht 7), weil `svelte-check` 4.x nur TS ≤ 6 unterstützt.

## Module im Core (Stand Roadmap-Ende)

`process` (externe Programme, inkl. Umgebungsvariablen) · `ffmpeg` (Suche/Fähigkeiten) · `source` (Quellen inkl. DVD/Blu-ray, Titel, Heuristik – `flag_titles_with_structure`: bei DVDs entscheiden die IFO-Zellsektoren (`dvd::ifo::disc_structure`), gleiche Sektoren = Duplikat, verschiedene nie, ein Titel aus den Zellen von ≥ 2 anderen = Play-All; ohne Struktur Längenregeln – CSS-Retry, nicht lesbare Titel mit Begründung in `SourceAnalysis.unreadable`; leere Fülltitel der Disc (ffprobe „looks empty (may consist of padding cells)“ oder laut IFO unter 1 s und unter 1024 Sektoren, `dvd::ifo::is_padding_title`) stehen getrennt in `SourceAnalysis.empty`, ohne Warnung und ohne Episodenplatz, und beenden die ISO-Aufzählung nicht; das UI zeigt sie neutral als „Leer“; Titel, die beim Analysieren nicht entschlüsselt oder gelesen werden können (DVD: CSS, Strukturschutz, Lesefehler bei intakter IFO; Blu-ray-Ordner: reiner Lesefehler, MPLS und Clipdateien vorhanden, nicht bei Schlüssel-/AACS-/BD+-Fehlern und nicht bei ISO), bleiben als auswählbare Titel mit `Title.rescue` (Grund, Dauer aus IFO/MPLS, keine Spuren); die Warteschlange kopiert sie immer sektorgenau (`queue::needs_sector_copy`, `copies_while_encoding`) und liest die Kopie neu aus (`source::reprobe_rescued` für die VOB, `source::reprobe_bluray_title` für den kopierten BD-Baum; ffprobe über `ffmpeg::ffprobe_beside`), UI-Chip „Wird gerettet“) · `dvd` (libdvdcss-Methoden, Fähigkeits-/DLL-Erkennung, DVD-Strukturschutz; `dvd::ifo` Zellen und Spielzeit (`pgc_playback_ms`, BCD) eines Titels, `dvd::css` Sektorzugriff über libdvdcss) · `bluray` (BD-Erkennung, MPLS-Parser, Disc-ID, KEYDB-Parser, Fähigkeitsstufen, BD+, Playlist-Verschleierung, Diagnose, optionale MakeMKV-/UHD-Anbindung) · `drives` (Laufwerke, Kopierschutz-Erkennung, laufende Entschlüsseler) · `export` (Remux, Staging, `.part`-Schreiben, Fortschritt, Lesefehler-Erkennung) · `encode` (Profile, HW-Encoder) · `tracks` (Spurenauswahl) · `metadata` (TMDB/TVmaze/Fanart.tv, Wikidata-Titel, `MetadataService`) · `disclabel` · `matching` (Titel → Episode per Alignment: dynamische Programmierung über Titel × Episoden, monoton, Schritte 1 Titel = 1 Episode / = 2–4 Episoden (+0,05) / Titel ist Extra (0,5) / Episode fehlt (0,4, nach dem letzten Titel kostenlos), Kosten = relative Laufzeitabweichung je Episode; Laufzeiten werden kalibriert (`runtime_scale`), wenn ≥ 3 Episodentitel einheitlich bei 55–90 % der Metadaten liegen (Sendeplatz-Laufzeiten wie TVmaze 30 min); `estimate_start_episode` zählt nur Titel ab halber typischer Länge; Titel unter `extra_ratio` × Median sind feste Extras, ein Titel ≈ Summe von ≥ 3 anderen ist „Alle abspielen“ und wird `Ignore`; ohne Laufzeiten der Reihe nach; `guess_kind` schätzt aus Laufzeiten und Disc-Name, ob Serie oder Film – Command `guess_media_kind`, ab `CONFIDENT_KIND` = 0,75 setzt die Zuordnung den Typ vor; `Assignment::NamedEpisodes` = von Hand getippter Titel, `Assignment::Unreadable` = nicht lesbarer Titel, hält seinen Episodenplatz frei; ohne Episodenliste fortlaufende Nummern) · `naming` (Jellyfin-Pfade; vorhandenen Serien-/Filmordner finden `find_media_folder`, eigener Zielordner `resolve_media_folder`, Command `find_media_folder`) · `nfo` (NFO/Artwork; `SidecarOptions` schaltet `.nfo` und `-thumb.jpg` je Episode ab – Einstellung `sidecars`, beim Einreihen in `JobMetadata.sidecars` festgehalten; Ordnerbilder und `tvshow.nfo` bleiben immer, weil `find_media_folder` den Serienordner daran wiedererkennt) · `archive` (Speicherplatz, Manifest, Prüfsummen) · `queue` (Warteschlange; „Gesamt“ = `Queue::overall_percent` über den laufenden Durchgang: offene Jobs und Jobs ohne `Job::earlier_round` – `Queue::add` auf leerlaufender Warteschlange und der Neustart (`QueueStore::load`) beginnen einen neuen Durchgang, fertige Jobs von früher zählen nicht mit; `Queue::remove_finished` + Command `queue_remove_finished` für „Aufräumen“, Rettungsmodus-Flags) · `rescue` (Rettungsexport über Fehlstellen; `rescue::sectors` sektorgenaue Rettung, `rescue::bluray` Blu-ray-Units) · `power` („Nach Abschluss herunterfahren“: `ShutdownSwitch` nur im Speicher – nach jedem Start aus, schaltet sich beim Auslösen selbst ab; `take` feuert, wenn ein Job-Schritt mit Fertig oder Fehler endet und `Queue::is_idle`, nie nach Abbrechen; `schedule_shutdown` ruft `shutdown.exe /s /t 60`, `abort_shutdown` `/a`) · `report` · `settings`.

Tauri-Schicht: `src-tauri/src/lib.rs` (Quellen, Export/Plan, Encoder), `meta.rs` (Einstellungen, Metadaten), `queue_cmds.rs` (Warteschlange, Benachrichtigungen, Auto-Auswerfen, Herunterfahren: Commands `shutdown_get`/`shutdown_set`/`shutdown_abort`, Ereignis `shutdown-changed`).

## Blu-ray

Blu-ray ist kein Sonderpfad neben der Pipeline, sondern eine Quelle wie DVD: Erkennung, Titel-/Playlistmodell, Metadaten, Zuordnung und Export bleiben identisch. Unterschiede liegen nur in Entschlüsselung und Fähigkeitsprüfung (`docs/bluray.md`, Tasks 20–31).

- **Fähigkeitsstufen:** `None`, `MetadataOnly`, `Aacs`, `AacsBdPlus`, `Full` (plus UHD-Voraussetzungen). Playlists sind ohne Schlüssel lesbar; Streams nicht.
- **Schlüssel:** libaacs liest `%APPDATA%\aacs\KEYDB.cfg` (Override in den Einstellungen). Disc-ID = SHA-1 über `AACS/Unit_Key_RO.inf`; die App prüft vorab, ob ein VUK/Unit-Key vorliegt, und gibt nie Schlüssel aus.
- **Fehler:** fehlender Schlüssel, gesperrtes Host-Zertifikat, fehlendes BD+-Material und Bus Encryption haben eigene Meldungen mit Handlungsweg.
- **BD+:** libbdplus mit VM (`%APPDATA%\bdplus\vm0`) oder gecachten Tabellen (`…\convtab`). Ohne Material wird gewarnt statt still fehlerhaftes Bild geliefert.
- **Verschleierung:** `disc.inf`, BD-J-Einstieg, Heuristik, manueller Override pro Disc-ID.
- **Optionale Backends:** MakeMKV (`makemkvcon`) für breite Abdeckung und UHD; laufende Hintergrund-Entschlüsseler werden erkannt und nur als Rückfall genutzt.
- **UHD** ist experimentell: AACS 2.x, Bus Encryption, LibreDrive/Firmware, HDR-Erhalt. Standard ist Remux.

## Erkennung: Strukturmodell (Task_41)

- **Struktur je Titel** (`source::Structure`): DVD = IFO-Zellsektoren, Blu-ray = Segmente aus Clip und Ein-/Ausstiegszeit der Playlist (`bluray_structure`, Schlüssel `(clip<<32)+ticks`; leer bei verschleierten Discs). `Title.structure_known` sagt, ob ein Titel dazu gehört.
- **Markierung:** `flag_titles_with_structure` (DVD: nur Struktur) bzw. `flag_titles_with_segments` (Blu-ray: zusätzlich Längensumme als Rückfall, weil Discs oft eine eigens kodierte Rolle aller Extras haben). Gleiche Segmente = `Duplicate`, ein Titel aus den Segmenten von ≥ 2 anderen = `PlayAll` (kurze Titel zählen als Teile mit), Titel ganz in einem doppelt so langen = `Part`, früherer Titel mit ≥ 80 % gemeinsamer Länge in beide Richtungen = `Variant` (bleibt gewählt, UI „Andere Fassung von Titel N“). Kurze Titel innerhalb einer strukturellen Play-All bleiben gewählt, sonst fehlte ihr Inhalt im Archiv. Mit genau einer Play-All sortiert `order_by_play_all` die Blu-ray-Titel nach ihrer Position darin.
- **Zuordnung:** Die Summenregel „Alle abspielen“ in `matching` gilt nicht für Titel mit bekannter Struktur; `isPlayAll` im UI ebenso. ≥ 3 gleich lange lange Titel sprechen für eine Serie. `refine_start_by_runtime` korrigiert die geschätzte Startfolge, wenn eine andere Folge eindeutig besser zu den Laufzeiten passt.
- **Metadaten der Disc:** `bluray::meta_title` liest `BDMV/META/DL/bdmt_*.xml` (ger > eng > andere, ohne ™/®/„Blu-ray“) und hat beim Namen Vorrang vor dem Disc-Label; `disclabel` versteht Zahlwörter (`SEASON_TWO`), `SEA`/`SSN`, „D1OF4“/„DISC 2 OF 4“ und reine Format-Labels (`DVD_VIDEO`, `BDROM`, …) als leer. DVD-Kapitel kommen, wenn ffprobe keine meldet, aus der IFO (`dvd::ifo::title_chapters`).
- **ISO-Aufzählung:** „not found“ beendet sie; ein einzelner Lesefehler wird erst gemeldet, wenn danach noch ein Titel lesbar ist (zwei Fehler in Folge = Ende der Disc). `queue::after_reprobe`: eine verlustfreie Blu-ray-Kopie, die ffprobe nicht liest, wird mit allgemeinen Maps exportiert.
- **UI:** Chip „N Blickwinkel“ bei Blu-ray-Titeln mit mehreren Winkeln.

## Rettungsmodus (verkratzte Discs, Task_32–34)

- FFmpeg kann unlesbare Sektoren nicht überspringen: `dvdvideo` bricht bei „Unable to read next block of PGC“ ab, `bluray:` wertet zwei defekte AACS-Units hintereinander als Dateiende. Beides endet mit Exit-Code 0, deshalb erkennt `export` Lesefehler an stderr (`has_read_error`) und meldet `ExportError::ReadError` statt einer abgeschnittenen Datei.
- `rescue::run_rescue` (Stufe 2) liest bis zur Fehlstelle, startet FFmpeg mit `-ss` dahinter neu (Sprünge 2, 5, 15, 60, 300 s, solange direkt wieder nichts lesbar ist) und fügt die Teile `<ziel>.rNN.part` mit dem concat-Demuxer (`-map 0 -c copy`) zusammen; Kapitel kommen per FFMETADATA, um die fehlende Zeit verschoben. Ergebnis: `RescueReport` mit Lücken, als Hinweis am Job.
- Die Warteschlange nutzt den Weg bei `Job.rescue` für das Einlesen (Staging) und den verlustfreien Export; MakeMKV-Titel und Kodieren aus Dateien bleiben beim normalen Weg.
- Stufe 3, sektorgenau (`Job.rescue_sectors`, Knopf „Sektorgenau retten“): `rescue::sectors::rescue_sectors` liest eine `SectorSource` ddrescue-artig in ein Abbild – vorwärts in Blöcken mit wachsendem Sprung hinter Fehlern, die übersprungenen Bereiche rückwärts, Fehlblöcke von beiden Enden eingrenzen, Rest einzeln mit 3 Versuchen; Unlesbares füllt `SectorSource::fill`. Eine Mapfile `<abbild>.map.json` (Lauflängen, alle 5 s und am Durchgangsende gespeichert) macht abgebrochene Läufe fortsetzbar; Zeitlimit 30 min pro Titel (`queue::SECTOR_RESCUE_LIMIT`), danach wird der Rest gefüllt und gemeldet.
  - **DVD:** `dvd::ifo` liest Titeltabelle (VMG), PTT, PGC und Zellen (BUP als Ersatz; bei Winkelblöcken nur Winkel 1) → `TitleSectors` mit absoluten Sektoren. `dvd::css::DvdTitleSource` lädt `libdvdcss-2.dll` zur Laufzeit (`LoadLibraryW`), holt den Titelschlüssel mit `dvdcss_seek(…, SEEK_KEY)` und liest die Zellen entschlüsselt linear in `item-<n>.vob` (Nullen als Füllung). Der Titel läuft danach als `TitleInput::RescuedVob` (MPEG-PS, `-fflags +genpts -probesize/-analyzeduration 200M -f mpeg`). Weil die VOB ihre Spuren anders ordnet als `dvdvideo`, merkt sich die Analyse `Title.stream_ids` (Index → MPEG-Stream-ID) und Export/Staging wählen Spuren per `-map 0:i:0x80?`; Staging behält so die Index-Reihenfolge der Analyse.
  - **Blu-ray:** `rescue::bluray::rescue_bluray_title` kopiert `AACS/`, `BDMV/` (ohne `STREAM/`) und `CERTIFICATE/` und liest nur die Clips der Playlist in 6144-Byte-Units (`FileSectorSource`, über das Dateisystem, verschlüsselt). Defekte Units werden zu 32 TS-Nullpaketen mit Copy-Permission 00, die libaacs nicht entschlüsselt. Danach `bluray:` auf `item-<n>.bd` mit derselben Playlist.
  - Abbilder liegen im Arbeitsordner `job-<id>/` und werden nach erfolgreichem Export gelöscht; `archive::cleanup_parts` lässt sie (keine `.part`-Endung) stehen, damit ein Abbruch fortsetzbar bleibt. MakeMKV-Titel, Ordner und Dateien bleiben beim normalen Weg; UHD mit Bus Encryption lässt sich nicht sektorweise retten.

## Arbeitsordner (Einlesen vor dem Kodieren)

- Soll kodiert werden, liest die Warteschlange die Disc zuerst verlustfrei in `<Arbeitsordner>/job-<id>/item-<n>.mkv` (Staging), damit die Disc früh wieder frei ist. Ohne Einstellung ist der Arbeitsordner `%LOCALAPPDATA%\…\work` auf dem Systemlaufwerk; `queue::choose_work_root` nimmt stattdessen `<Archiv-Ordner>/.plattenbau-arbeit`, wenn dort mehr Platz frei ist (eine ganze Disc passt oft nicht auf C:, die Archivplatte ist leer). Ein selbst gewählter Arbeitsordner (`settings.work_dir`) gilt immer.
- Archiv-Ordner entstehen erst mit der ersten kodierten Datei (siehe `docs/conventions.md`). Damit das beim Einlesen nicht wie ein Fehler aussieht, schreibt das Protokoll „Einlesen Titel N in den Arbeitsordner (Ziel beim Kodieren: …)“ und danach „zwischengespeichert: <Datei>“; die Warteschlange zeigt dazu einen Hinweis (`phaseHint`) und markiert eingelesene Titel als „eingelesen“ (`itemLabel`).
- Läuft eine Platte voll, meldet `export` `ExportError::DiskFull` mit dem Ordner und Laufwerk, das wirklich voll ist; beim Einlesen heißt es ausdrücklich „Arbeitsordner ist voll“ mit Hinweis auf die Einstellungen (früher stand dort irreführend „Zielfestplatte ist voll“).
- Eingelesene Daten bleiben nicht liegen: `queue::remove_job_work` räumt sie nach Abschluss und beim Entfernen eines Auftrags weg (auch in einem anderen Arbeitsordner als dem aktuellen), `queue::cleanup_work_root` beim App-Start alle `job-<id>`-Ordner ohne Auftrag; ein leerer `.plattenbau-arbeit` verschwindet wieder.

## Auslieferung

`npm run tauri build` erzeugt einen NSIS-Installer (`target/release/bundle/nsis/`, Installation pro Benutzer). FFmpeg/ffprobe werden als `externalBin` neben die Exe gelegt; Lizenzdateien (`licenses/`) als Ressourcen. libdvdcss, libaacs und libbdplus werden als DLL-Ressourcen neben die Exe gelegt (LGPL bzw. GPL, Lizenztexte liegen bei); die KEYDB wird nicht gebündelt, sondern zur Laufzeit nach `%APPDATA%\aacs\KEYDB.cfg` geladen. `beforeBuildCommand` erzeugt `src-tauri/licenses/THIRD_PARTY_LICENSES.txt` (`scripts/third-party-licenses.mjs`). Prüfung: `scripts/verify-bundle.ps1`. Keine Code-Signierung (SmartScreen-Hinweis in der README).

## Design

Visueller Entwurf und Gestaltungsregeln der Oberfläche: `docs/design.md`.

## Offene Entscheidungen

- Speicherort der API-Schlüssel (Konfigurationsdatei vs. Windows Credential Manager) – klärt Task_15.

---

Pflege: Bei Änderungen an Stack oder Architektur diese Datei sofort aktualisieren.
