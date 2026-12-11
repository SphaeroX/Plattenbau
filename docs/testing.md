# Testing-Strategie

> Wann lesen: bevor du Tests schreibst oder die Test-Konfiguration änderst.

## Testing-Suite

- **Rust: `cargo test`** – eingebauter Standard, schneller Zyklus, keine Zusatzabhängigkeit. HTTP-Mocks mit `wiremock` oder `httpmock`.
- **Frontend: Vitest** – nativer Partner von Vite, passt zu Svelte/TypeScript. Komponenten-Tests mit `@testing-library/svelte` + `jsdom`.

## TDD-Ablauf (verbindlich)

1. Red: Test schreiben, ausführen, Fehlschlag prüfen.
2. Green: minimalen Code schreiben, bis der Test besteht.
3. Refactor: aufräumen, Tests bleiben grün.

## Befehle

```bash
cargo test --workspace             # alle Rust-Tests (Core + Tauri-App)
cargo test --test naming           # eine Integrationstest-Datei, hier tests/naming.rs
cargo test season_path             # Tests nach Namensfilter
cargo test -p plattenbau-core      # nur Core-Library
npm test                           # alle UI-Tests (vitest run)
npx vitest run tests/ui/Queue.test.ts   # eine UI-Testdatei
npx vitest run -t "zeigt Fortschritt"   # einzelner UI-Test nach Name
npm run test:watch                 # Watch-Modus
```

Ein nacktes `cargo test` testet nur das Root-Paket (Core), nicht die Tauri-App. Unter Linux braucht der Build der Tauri-App die GTK/WebKit-Entwicklungspakete (`libwebkit2gtk-4.1-dev`, `libgtk-3-dev`) und Dateien in `src-tauri/binaries/` mit Linux-Zielsuffix (Platzhalter genügen für `cargo check`/`clippy`); Tests in `tests/process.rs` und `real_sidecar_supports_dvd_video` setzen Windows bzw. FFmpeg mit `dvdvideo` voraus. Vor dem ersten Rust-Build auf einem frischen Klon einmal `node scripts/third-party-licenses.mjs` ausführen (tauri-build verlangt die Bundle-Ressource `src-tauri/licenses/THIRD_PARTY_LICENSES.txt`). Integrationstests mit echtem FFmpeg erwarten den Sidecar in `src-tauri/binaries/` (einmalig `scripts/fetch-ffmpeg.ps1`) oder `PLATTENBAU_FFMPEG_DIR`. Der Rust-Build der Tauri-App braucht außerdem jede in `tauri.conf.json` gebündelte Datei aus `src-tauri/binaries/`, also auch `libaacs.dll` und `libbdplus.dll` (einmalig `scripts/fetch-bluray.ps1`); fehlt eine, bricht schon `cargo test --workspace` mit „resource path … doesn't exist“ ab. CI und Release führen deshalb beide Fetch-Skripte aus, `tests/bundle_config.rs` prüft das.

## Welche Tests wann ausführen

- Änderungen im Core → `cargo test -p plattenbau-core` und die betroffene Datei unter `tests/`.
- Änderungen in `src-tauri/` → `cargo test` komplett.
- Änderungen in `src/` (Svelte) → betroffene Datei unter `tests/ui/`.
- Änderungen an gemeinsam genutzten Typen/Commands (Core ↔ Frontend) → beide Suiten komplett.

## Echte Discs als Regressionstests

`tests/disc_fixtures.rs` spielt jede Datei aus `tests/fixtures/discs/*.json` durch die ganze Erkennung (Flags mit Struktur → Serie/Film → Startepisode → Episodenplan), einmal mit den gespeicherten und einmal mit genauen Laufzeiten. Eine Fixture enthält `origin` (`real`/`synthetic`), `label`, `expect` (Art, Staffel, Disc, Startepisode, Flags und Plan je Titelnummer), `episodes` (nur Nummern/Laufzeiten), `structure` (IFO-Zellen je Titel) und die `analysis` (`SourceAnalysis`, Pfade durch `DISC/` ersetzt, keine Disc-ID). Erkennt Plattenbau eine Disc falsch, kommt sie als neue Fixture dazu (zuerst rot), dann wird die Logik korrigiert. In der App speichert der Knopf „Disc-Struktur speichern (für Fehlerberichte)“ auf der Zuordnungsseite eine solche Datei (Command `export_disc_fixture`, reine Funktion `report::disc_fixture`); sie trägt `"expectChecked": false` und wird erst nach Prüfen und Ergänzen von `expect` (dann `true`) vom Replay geprüft.

## Manuelles Prüfprotokoll: DVD-Titel endet still zu früh

Nachstellen mit einer synthetischen DVD geht mit den vorhandenen Helfern nicht: libdvdnav braucht echte NAV-Pakete (PCI/DSI mit VOBU-Zeiten und Sprungzielen) und eine vollständige VMG/VTS-Struktur, FFmpegs DVD-Muxer schreibt nur Platzhalter. Deshalb an der echten Disc (Two and a Half Men S12 D1, Laufwerk `E:` anpassen), im Ordner des Sidecars:

1. `ffmpeg -hide_banner -loglevel debug -f dvdvideo -title 3 -i E: -map 0 -c copy -f null - 2> titel3-trim1.txt`
2. `ffmpeg -hide_banner -loglevel debug -f dvdvideo -trim 0 -title 3 -i E: -map 0 -c copy -f null - 2> titel3-trim0.txt`
3. Zum Vergleich `-title 11` statt `-title 3` (ohne Füllzelle).
4. Die Ordner-Kopie `VIDEO_TS\*.IFO` (nur die IFO-Dateien, wenige KB).

Zurückschicken: die drei Textdateien und die IFOs. Darin interessiert, nach welcher Zeile „new cell“ bzw. „Skipping padding cell“ das Lesen endet und ob es mit `-trim 0` durchläuft. Erst danach wird über `-trim 0` entschieden.

## Fertig-Kriterien

Eine Aufgabe ist fertig, wenn mechanisch prüfbar gilt:

1. Betroffene Tests grün; vor Abschluss eines Roadmap-Tasks `cargo test --workspace` und `npm test` komplett grün.
2. `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `npm run lint`, `npm run check` und `npm run format:check` ohne Fehler.
3. Kein bestehender Test wurde geändert, gelöscht oder abgeschwächt (außer ausdrücklich beauftragt).

## Harte Regeln

- Bei fehlschlagendem Test wird die Implementierung korrigiert, nicht der Test.
- Höchstens 3 Reparaturversuche pro fehlschlagendem Test; danach anhalten und berichten.
- Muss ein bestehender Test geändert werden: Grund nennen und Freigabe abwarten.
- Tests setzen **nie** Internet, ein echtes optisches Laufwerk, eine bestimmte GPU oder echte API-Schlüssel voraus.

## Teststruktur

- Unit-Tests: im Rust-Modul (`#[cfg(test)] mod tests`) für private Logik.
- Integrationstests (Rust): `tests/<bereich>.rs` im Hauptverzeichnis, z. B. `tests/naming.rs`, `tests/episode_matching.rs`.
- UI-Tests: `tests/ui/<Komponente>.test.ts` (per `include` in `vitest.config.ts`); Tests mit Runes-Zustand (`$state` für `$bindable`-Props) heißen `*.svelte.test.ts`, `$state` nur als Variablen-Initialisierer. `tests/ui/setup.ts` räumt nach jedem Test auf.
- Offline-HTTP: `tests/common/http.rs::TestServer` (eigener Mini-Server, Fixtures in `tests/fixtures/tmdb|tvmaze|fanart|wikidata`).
- Gemeinsame Test-Helfer: `tests/common/mod.rs` (`mod common;` in der Testdatei) – `ffmpeg_paths()`, `VideoSpec` + `generate_video()` für synthetische Videos (Spuren mit Sprache, Kapitel, Untertitel, interlaced, MKV oder MPEG-2), `ffprobe_json()`, `scratch_dir()`.
- Prozess-Mocks: eigenes `ProcessRunner`-Fake in der Testdatei (Beispiel `tests/ffmpeg_status.rs`, `tests/dvd_css.rs` prüft `CommandSpec.env`).
- Nicht lesbare Titel & manuelle Benennung: `tests/unreadable_titles.rs` (Core) sowie `tests/ui/planManual.test.ts`, `tests/ui/MatchTableManual.svelte.test.ts`, `tests/ui/TitleTableUnreadable.svelte.test.ts`, `tests/ui/ManualMedia.test.ts`.
- Bundle-Konfiguration: `tests/bundle_config.rs` prüft, dass FFmpeg, libdvdcss-DLL und Lizenzen in `tauri.conf.json` bzw. den Skripten verankert bleiben.
- Blu-ray (Tasks 20–31): `tests/bluray_source.rs`, `bluray_disc_info.rs`, `bluray_capability.rs`, `keydb.rs`, `bluray_mpls.rs`, `bluray_input.rs`, `bluray_setup.rs`, `bluray_aacs.rs`, `bdplus.rs`, `playlist_obfuscation.rs`, `bluray_diagnostics.rs`, `bluray_transparent.rs`, `makemkv.rs`, `makemkv_export.rs`, `uhd.rs`, `uhd_encode.rs`, `decrypter.rs`, `dvd_structural.rs`, `bluray_diagnostics.rs`. Fixtures sind kleine Bytes/Bäume; DLLs, KEYDB, MakeMKV und Laufwerke werden gefakt. Dazu `bluray_iso.rs` (Titelliste eines Abbilds), `bluray_playlist_facts.rs` (Kapitel und Sprachen aus der Playlist), `bluray_chapters.rs` (Kapitel im Export, inkl. Lauf mit echtem FFmpeg), `bluray_libbluray.rs` (das echte libbluray im Sidecar liest die Playlist-Fixtures und meldet dieselben Laufzeiten wie der eigene Parser), `aacs_real_layout.rs` (MKB-Kopf und Content-Zertifikat im echten Aufbau), `text_encoding.rs` (kein doppelt kodierter Text) und `tauri_commands.rs` (langsame Commands sind `async`). Fixtures für Disc-Dateien bilden das echte Format nach (Quelle im Kommentar nennen, z. B. libbluray/libaacs), nie ein für den Test erfundenes: sonst bleiben Parser und Test gemeinsam falsch und grün.
- Schlanke Warteschlange für die Oberfläche: `tests/queue_ui_view.rs` (`Queue::ui_view` lässt Metadaten und Titeldetails weg, behält alles für die Warteschlangen-Seite, 30 Discs bleiben unter 250 KB je Ereignis).
- Gesamtfortschritt je Durchgang: `tests/queue_model.rs` (Neustart, neuer Durchgang, Erneut), UI `tests/ui/queueActivity.test.ts` (`overallPercent`).
- Nach Abschluss herunterfahren: `tests/power.rs` (Auslösen, Selbst-Abschalten, Befehl über Fake-`ProcessRunner` – nie echtes Herunterfahren), UI `tests/ui/ShutdownToggle.test.ts`.
- Restzeit über alle Titel und Jobs: `tests/ui/queueEta.test.ts` (`jobEtaSecs`, `overallEtaSecs`).
- Zusatzdateien je Episode abschaltbar: `tests/nfo.rs` (`write_archive_metadata_with`), `tests/settings_extended.rs` (Standard an, alte Einstellungen/Jobs), UI `tests/ui/SettingsForm.svelte.test.ts`.
- Serien-/Filmordner wiederverwenden: `tests/media_folder.rs` (ID im NFO, Name ohne Jahr, Remake mit anderer ID, eigener Ordner), UI `tests/ui/MatchMediaDir.test.ts`, `tests/ui/OutputMediaDir.test.ts`.
- Titelsprache/Ersatzsprache: `tests/metadata_tmdb.rs` (Platzhalter „Episode 3“ → Ersatzsprache), `tests/metadata_sources.rs` und `tests/metadata_wikidata.rs` (`fallback_titles`, `title_fallback`), UI `tests/ui/MatchTitleLanguage.test.ts`.
- Erkennung (Task_41): `tests/title_flags.rs` (Struktur, Fassungen/Teile, kurze Teile einer Play-All, Füllzellen unter 1 s = Duplikat des Titels ohne Füllzelle), `tests/disc_fixtures.rs::fuellzellen_titel_ergeben_keine_zusaetzlichen_episoden` (Fixture `two_and_a_half_men_s12d1.json`: genau E01–E08), `tests/bluray_structure.rs` (Segmente, Reihenfolge, eigene Extras-Rolle), `tests/bluray_meta_title.rs`, `tests/disc_label.rs`, `tests/dvd_ifo.rs` (Kapitel), `tests/dvd_empty_title.rs` (ISO-Aufzählung), `tests/matching.rs` (`start_by_runtime`), `tests/media_kind.rs`, `tests/rescue_pending.rs` (`after_reprobe`), UI `tests/ui/titleFilter.test.ts`, `tests/ui/TitleTableRescue.svelte.test.ts` (Blickwinkel).
- Rettungsmodus (Tasks 32–33): `tests/export_read_error.rs` (Lesefehler-Marker, kein abgeschnittener Erfolg), `tests/rescue.rs` (Sprünge, Bericht, Kapitelverschiebung), `tests/rescue_export.rs` (simulierte Disc mit Fehlstellen; ein Lauf mit echtem FFmpeg, bei dem nur die Fehlstelle gespielt wird), `tests/queue_rescue.rs` (`rescuable`/`rescue`, Executor im Rettungsmodus), `tests/ui/QueueRescue.test.ts`. FFmpeg wird mit einem Fake-Runner gespielt, der `-progress`-Zeilen und stderr liefert und die `.part`-Datei anlegt.
- Sektorgenaue Rettung (Task_34): `tests/rescue_sectors.rs` (simulierte Disc mit defekten/flackernden Sektoren, Fake-Uhr für das Zeitlimit, Abbruch und Fortsetzen über die Mapfile, 3 Mio. Sektoren als Laufzeitwächter), `tests/rescue_bluray.rs` (Null-Unit, Strukturkopie, echtes FFmpeg liest eine M2TS mit Null-Unit), `tests/dvd_ifo.rs` (synthetische VMG-/VTS-IFOs: Titel, Programme, Winkelblöcke, BUP-Ersatz, Zellenkarte), `tests/dvd_css_source.rs` (echte `libdvdcss-2.dll` neben dem Sidecar gegen eine unverschlüsselte Abbilddatei; libdvdcss öffnet Dateien wie eine Disc), `tests/rescue_vob.rs` (Stream-IDs aus der Analyse, Mapping per `0:i:`, echtes FFmpeg mit einer VOB vom DVD-Muxer), `tests/queue_rescue_sectors.rs` (Blu-ray-Weg durch die Warteschlange, Aufräumen lässt Abbilder liegen), `tests/ui/QueueRescueSectors.test.ts`. Ein echtes Laufwerk mit Kratzer bleibt manuelles Prüfprotokoll.
- Arbeitsordner und volle Platte: `tests/work_folder.rs` (`ExportError::DiskFull` nennt den vollen Ordner, Wahl des Arbeitsordners nach freiem Platz mit Fake-`DiskSpace`, Aufräumen eingelesener Daten), `tests/queue_log.rs` (Protokoll nennt beim Einlesen den Arbeitsordner) und `tests/ui/QueuePhase.test.ts` (Hinweis und „eingelesen“ in der Warteschlange).
- DVD-Titel, die still zu früh enden: `tests/dvd_short_read.rs` (Fake-FFmpeg mit Exit-Code 0 und kurzer `-progress`-Zeit → `ExportError::Incomplete` beim Einlesen, verlustfreien Export und Kodieren; Toleranz; Warteschlange bucht den Titel nicht als eingelesen).
- Ausweichen auf die sektorgenaue Kopie: `tests/dvd_sector_fallback.rs` (`queue::with_sector_fallback` mit Fake-Ausweichweg, Längenprüfung der Kopie mit `export::run_whole_title`, Verdrahtung in `read_item`/`encode_item` mit einem „Laufwerk“ ohne IFO – der Ausweichweg wird versucht und scheitert dort). Der erfolgreiche Ausweichweg selbst braucht ein echtes Laufwerk (siehe Prüfprotokoll unten).
- Rettungsmodus und stilles frühes Ende: `tests/rescue_silent_end.rs` (Teil endet ohne Fehler nach 4 s → Lücke im `RescueReport`, kein vollständiger Erfolg).
- Ausweg bei zu kurzem DVD-Titel: `tests/incomplete_rescuable.rs` (`Incomplete` auch nach Sektorkopie bzw. unbrauchbarer Zwischendatei → „Mit Lücken retten“ angeboten, Rettung endet mit Lücke im Bericht).
- Disc-Abgleich vor dem Lesen vom Laufwerk: `tests/disc_check.rs` (Fake-`DriveProvider` über `JobExecutor::drives`; andere/keine Disc → nichts gelesen, alte Aufträge und unbekannte Labels ungeprüft, Label beim Einreihen).
- Abbruchfehler im Protokoll: `tests/queue_fail_log.rs` (`Queue::fail` setzt Status und Fehler und schreibt ihn als letzte Protokollzeile).
- Unbrauchbare Zwischendateien alter Aufträge: `tests/staged_unusable.rs` („Erneut“ bei kaputter oder zu kurzer Zwischendatei liest neu ein, brauchbare bleibt, nur einmal neu einlesen, Rettungs-Zwischendatei bleibt).
- Freier Speicherplatz bei schon geschriebener Zieldatei („Erneut“): `tests/archive.rs` (`system_disk_space_works_for_an_existing_target_file`, echtes `GetDiskFreeSpaceExW` auf Windows).
- Blu-ray-UI: `tests/ui/BlurayStatus.test.ts`, `NewDiscBluray.test.ts`, `TitleTableBluray.test.ts`, `SettingsBluray.test.ts`.
- Testdaten: kleine handgeschriebene Fixtures (ffprobe-JSON, API-Antworten) in `tests/fixtures/`; synthetische Videos/DVD-Strukturen werden per FFmpeg nach `tests/fixtures/generated/` erzeugt (ignoriert).
- Nur manuell Prüfbares (echte Disc, GPU-Encoder, Optik) wird als Prüfprotokoll in der Task-Datei notiert – zusätzlich, nie anstelle automatischer Tests.

---

Pflege: Bei Änderungen an Testing-Suite oder -Strategie diese Datei sofort aktualisieren.
