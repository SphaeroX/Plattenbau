# Tech-Stack und Architektur

> Wann lesen: vor Strukturänderungen, neuen Komponenten, neuen Abhängigkeiten.

## Tech-Stack

- Sprache/Runtime: Rust stable (Pin über `rust-toolchain.toml`, Target `x86_64-pc-windows-msvc`), Edition 2024.
- Desktop-Hülle: Tauri v2 (WebView2 unter Windows); Plugins: `dialog`, `notification`, `single-instance`.
- Frontend: Svelte + TypeScript, gebaut mit Vite; Node ≥ 26, Paketmanager npm.
- Video: FFmpeg/ffprobe als externe Prozesse (Tauri-Sidecar, `externalBin`). Ziel: FFmpeg ≥ 7.1 mit `dvdvideo`-Demuxer (libdvdnav/libdvdread). CSS-Entschlüsselung über libdvdcss (statisch im Build bzw. `libdvdcss-2.dll` als Sidecar).
- Metadaten: TMDB (Hauptquelle), TVmaze (Fallback, ohne Key, nur Englisch), Wikidata (ohne Key: übersetzt englische TVmaze-Serien- und Episodentitel in die Metadatensprache, Zuordnung über den englischen Titel), Fanart.tv (optional). Kein kostenpflichtiger Dienst.
- Datenhaltung: lokal im App-Datenordner (Einstellungen, Metadaten-Cache, Warteschlange); das Archiv selbst sind Dateien auf dem Ziel-Laufwerk.

## Architektur

- **Core-Library** (`plattenbau-core`): gesamte Fachlogik – Quellanalyse, Metadaten-Provider, Episodenzuordnung, Benennung, NFO, Befehlsaufbau für FFmpeg, Warteschlange. Keine Abhängigkeit zu Tauri.
- **Tauri-App** (`src-tauri/`): dünne Schicht aus Commands und Events, die den Core aufruft. Keine Fachlogik.
- **Frontend** (`src/`): Svelte-Oberfläche, spricht nur über Tauri-Commands/Events mit dem Kern.
- **Grenzen hinter Traits:** externe Prozesse (FFmpeg), HTTP (Metadaten-Provider), Laufwerke/Windows-APIs, Dateisystem-Abfragen (freier Speicher). Grund: Tests laufen ohne Internet, Laufwerk und echte FFmpeg-Seiteneffekte.
- **Externe Prozesse leben nicht länger als die App:** `SystemRunner` hängt jedes Kind an ein Windows-Job-Objekt (`KILL_ON_JOB_CLOSE`). Ein FFmpeg, das nach dem Schließen des Fensters weiterläuft, liest sonst unsichtbar weiter von der Disc und bremst den nächsten Lauf fast bis zum Stillstand.
- **Nur eine App-Instanz:** `tauri-plugin-single-instance` (als erstes Plugin registriert) holt bei einem zweiten Start nur das laufende Fenster nach vorn. Zwei Instanzen würden dieselbe gespeicherte Warteschlange gleichzeitig abarbeiten.
- **Ein Leser pro Disc:** Analyse und Schnell-Export werden abgelehnt, solange die Warteschlange dieselbe Quelle liest (`Queue::reads_from`); umgekehrt starten Disc-Jobs nicht, solange Analyse/Schnell-Export laufen (`DirectUse` in `src-tauri/src/lib.rs`).
- **Protokolldatei:** Alle FFmpeg-/ffprobe-Aufrufe der App laufen über `applog::LoggingRunner` (in der Tauri-Schicht `crate::runner(app)`), Job-Schritte über `queue::LoggingExecutor`. Ziel: `<AppLog>/plattenbau.log` (`%LOCALAPPDATA%\de.plattenbau.app\logs`), ab 5 MB wird nach `plattenbau.log.1` rotiert.
- **Reine Funktionen bevorzugen** für Befehlsaufbau, Parser, Zuordnung und Benennung – dort liegt das meiste Risiko, und so ist es direkt testbar.
- Die Projektwurzel ist ein Cargo-Paket (Workspace-Root), damit Integrationstests in `tests/` im Hauptverzeichnis liegen.

## Umgebung

- Rust ausschließlich über rustup mit `rust-toolchain.toml`; Komponenten `rustfmt`, `clippy`.
- JavaScript-Abhängigkeiten ausschließlich mit `npm`; `package-lock.json` wird versioniert.
- FFmpeg-Binaries liegen lokal in `src-tauri/binaries/` (ignoriert) bzw. werden per Pfad konfiguriert; nie global voraussetzen.
- API-Schlüssel nie im Repo; nur lokal (Einstellungen bzw. `.env`, ignoriert).

## Projektstruktur (seit Task_01)

- Root-`Cargo.toml`: Workspace + Paket `plattenbau-core` (Quellen in `core/src/`), Mitglied `src-tauri` (`plattenbau-app`).
- Frontend: Vite + Svelte 5 + TypeScript in `src/` (Einstieg `src/main.ts`, Tokens `src/lib/styles/tokens.css`, Tauri-Aufrufe gebündelt in `src/lib/api.ts`).
- Schriften lokal über `@fontsource/*` (kein Google-Fonts-Abruf zur Laufzeit).
- FFmpeg 9.1 (gyan.dev release-full, GPL v3, mit libdvdnav/libdvdread und statischem libdvdcss) als Tauri-Sidecar `src-tauri/binaries/ffmpeg-x86_64-pc-windows-msvc.exe` bzw. `ffprobe-…`; beschafft per `scripts/fetch-ffmpeg.ps1` (prüft SHA-256). Zusätzlich `libdvdcss-2.dll` (GPL-2.0+, MSYS2-Paket, ebenfalls per Prüfsumme) als Resource neben die App-Exe für fremde FFmpeg-Builds ohne statische Einbindung. Suche: Einstellung → `PLATTENBAU_FFMPEG_DIR` → Ordner der .exe (+ `binaries/`).
- `.taurignore` verhindert, dass `tauri dev` bei Änderungen außerhalb der Rust-Quellen neu baut (die Wurzel ist ein Cargo-Paket).
- TypeScript 6 (nicht 7), weil `svelte-check` 4.x nur TS ≤ 6 unterstützt.

## Module im Core (Stand Roadmap-Ende)

`process` (externe Programme, inkl. Umgebungsvariablen; `spawn_logged` liefert stderr zeilenweise schon während des Laufs, im Speicher bleibt nur das Ende; Kindprozesse sterben mit der App) · `applog` (`EventLog`, `FileLog` mit Zeitstempel und Rotation, `LoggingRunner`: Befehlszeile, stderr, Fortschritts-Herzschlag pro Minute, Ergebnis) · `ffmpeg` (Suche/Fähigkeiten) · `source` (Quellen, Titel, Heuristik, CSS-Retry, nicht lesbare Titel mit Begründung in `SourceAnalysis.unreadable`) · `dvd` (libdvdcss-Methoden, Fähigkeits-/DLL-Erkennung) · `drives` (Laufwerke, Kopierschutz-Erkennung) · `export` (Remux, Staging, `.part`-Schreiben, Fortschritt; Wächter `Patience`/`STALL_TIMEOUT`: 15 min ohne Fortschritt → FFmpeg wird beendet, `ExportError::Stalled`; vor der ersten Ausgabe zusätzlich die Startposition des Teilbereichs als Schonfrist) · `encode` (Profile, HW-Encoder) · `tracks` (Spurenauswahl) · `metadata` (TMDB/TVmaze/Fanart.tv, Wikidata-Titel, `MetadataService`) · `disclabel` · `matching` (Titel → Episode; `Assignment::NamedEpisodes` = von Hand getippter Titel, `Assignment::Unreadable` = nicht lesbarer Titel, hält seinen Episodenplatz frei; ohne Episodenliste fortlaufende Nummern) · `naming` (Jellyfin-Pfade) · `nfo` (NFO/Artwork) · `archive` (Speicherplatz, Manifest, Prüfsummen) · `queue` (Warteschlange; `claim` = planen und sofort als laufend markieren, `execute_action` fasst einen Job nur an, solange er im eigenen Laufzustand ist, `LoggingExecutor`, `QueueStore::save_if_changed` schreibt nur bei bleibenden Änderungen, `remove_stale_work_dirs` räumt Arbeitsordner entfernter Jobs ab) · `report` · `settings`.

Tauri-Schicht: `src-tauri/src/lib.rs` (Quellen, Export/Plan, Encoder), `meta.rs` (Einstellungen, Metadaten), `queue_cmds.rs` (Warteschlange, Benachrichtigungen, Auto-Auswerfen). Protokoll: `LogState` in `lib.rs`, Commands `log_file_path` und `open_log_folder`; Panics landen über einen Hook ebenfalls in der Datei.

## Auslieferung

`npm run tauri build` erzeugt einen NSIS-Installer (`target/release/bundle/nsis/`, Installation pro Benutzer). FFmpeg/ffprobe werden als `externalBin` neben die Exe gelegt; Lizenzdateien (`licenses/`) als Ressourcen. `beforeBuildCommand` erzeugt `src-tauri/licenses/THIRD_PARTY_LICENSES.txt` (`scripts/third-party-licenses.mjs`). Prüfung: `scripts/verify-bundle.ps1`. Keine Code-Signierung (SmartScreen-Hinweis in der README).

## Design

Visueller Entwurf und Gestaltungsregeln der Oberfläche: `docs/design.md`.

## Offene Entscheidungen

- Speicherort der API-Schlüssel (Konfigurationsdatei vs. Windows Credential Manager) – klärt Task_15.

---

Pflege: Bei Änderungen an Stack oder Architektur diese Datei sofort aktualisieren.
