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

Ein nacktes `cargo test` testet nur das Root-Paket (Core), nicht die Tauri-App. Unter Linux braucht der Build der Tauri-App die GTK/WebKit-Entwicklungspakete (`libwebkit2gtk-4.1-dev`, `libgtk-3-dev`) und Dateien in `src-tauri/binaries/` mit Linux-Zielsuffix (Platzhalter genügen für `cargo check`/`clippy`); Tests in `tests/process.rs` und `real_sidecar_supports_dvd_video` setzen Windows bzw. FFmpeg mit `dvdvideo` voraus; `tests/process_stream.rs` prüft denselben Runner über die jeweilige System-Shell und läuft überall. Unter Linux genügt `PLATTENBAU_FFMPEG_DIR=/usr/bin` mit einem System-FFmpeg für die übrigen Integrationstests. Vor dem ersten Rust-Build auf einem frischen Klon einmal `node scripts/third-party-licenses.mjs` ausführen (tauri-build verlangt die Bundle-Ressource `src-tauri/licenses/THIRD_PARTY_LICENSES.txt`). Integrationstests mit echtem FFmpeg erwarten den Sidecar in `src-tauri/binaries/` (einmalig `scripts/fetch-ffmpeg.ps1`) oder `PLATTENBAU_FFMPEG_DIR`.

## Welche Tests wann ausführen

- Änderungen im Core → `cargo test -p plattenbau-core` und die betroffene Datei unter `tests/`.
- Änderungen in `src-tauri/` → `cargo test` komplett.
- Änderungen in `src/` (Svelte) → betroffene Datei unter `tests/ui/`.
- Änderungen an gemeinsam genutzten Typen/Commands (Core ↔ Frontend) → beide Suiten komplett.

## Fertig-Kriterien

Eine Aufgabe ist fertig, wenn mechanisch prüfbar gilt:

1. Betroffene Tests grün; vor Abschluss eines Roadmap-Tasks `cargo test --workspace` und `npm test` komplett grün.
2. `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `npm run lint`, `npm run check` und `npm run format:check` ohne Fehler.
3. Kein bestehender Test wurde geändert, gelöscht oder abgeschwächt (außer ausdrücklich beauftragt).

## Harte Regeln

- Bei fehlschlagendem Test wird die Implementierung korrigiert, nicht der Test.
- Höchstens 3 Reparaturversuche pro fehlschlagendem Test; danach anhalten und berichten.
- Muss ein bestehender Test geändert werden: Grund nennen und Freigabe abwarten.
- Tests setzen **nie** Internet, ein echtes DVD-Laufwerk, eine bestimmte GPU oder echte API-Schlüssel voraus.

## Teststruktur

- Unit-Tests: im Rust-Modul (`#[cfg(test)] mod tests`) für private Logik.
- Integrationstests (Rust): `tests/<bereich>.rs` im Hauptverzeichnis, z. B. `tests/naming.rs`, `tests/episode_matching.rs`.
- UI-Tests: `tests/ui/<Komponente>.test.ts` (per `include` in `vitest.config.ts`); Tests mit Runes-Zustand (`$state` für `$bindable`-Props) heißen `*.svelte.test.ts`, `$state` nur als Variablen-Initialisierer. `tests/ui/setup.ts` räumt nach jedem Test auf.
- Offline-HTTP: `tests/common/http.rs::TestServer` (eigener Mini-Server, Fixtures in `tests/fixtures/tmdb|tvmaze|fanart|wikidata`).
- Gemeinsame Test-Helfer: `tests/common/mod.rs` (`mod common;` in der Testdatei) – `ffmpeg_paths()`, `VideoSpec` + `generate_video()` für synthetische Videos (Spuren mit Sprache, Kapitel, Untertitel, interlaced, MKV oder MPEG-2), `ffprobe_json()`, `scratch_dir()`.
- Prozess-Mocks: eigenes `ProcessRunner`-Fake in der Testdatei (Beispiel `tests/ffmpeg_status.rs`, `tests/dvd_css.rs` prüft `CommandSpec.env`).
- Hänger & Protokoll: `tests/process_stream.rs` (Zeilen trotz ungültigem UTF-8, stderr live und begrenzt, Abbruch), `tests/applog.rs` (Logdatei, Rotation, `LoggingRunner`, echter Queue-Lauf mit Logdatei), `tests/export_stall.rs` (Wächter mit Fake-FFmpeg und Millisekunden-Grenzen über `run_command_with_progress`), `tests/queue_safety.rs` (Abbrechen + Erneut, `claim`, Laufwerks-Belegung, Arbeitsordner, Platzschätzung), `tests/ui/LogInfo.test.ts`. Das Windows-Job-Objekt hat einen Unit-Test in `core/src/process.rs` (`cfg(windows)`).
- Nicht lesbare Titel & manuelle Benennung: `tests/unreadable_titles.rs` (Core) sowie `tests/ui/planManual.test.ts`, `tests/ui/MatchTableManual.svelte.test.ts`, `tests/ui/TitleTableUnreadable.svelte.test.ts`, `tests/ui/ManualMedia.test.ts`.
- Verdrahtung der Tauri-Schicht: `tests/app_wiring.rs` prüft am Quelltext, dass das Einzelinstanz-Plugin zuerst registriert ist, FFmpeg nur über `runner(app)` gestartet wird und Jobs nur über `claim` starten.
- Bundle-Konfiguration: `tests/bundle_config.rs` prüft, dass FFmpeg, libdvdcss-DLL und Lizenzen in `tauri.conf.json` bzw. den Skripten verankert bleiben.
- Testdaten: kleine handgeschriebene Fixtures (ffprobe-JSON, API-Antworten) in `tests/fixtures/`; synthetische Videos/DVD-Strukturen werden per FFmpeg nach `tests/fixtures/generated/` erzeugt (ignoriert).
- Nur manuell Prüfbares (echte Disc, GPU-Encoder, Optik) wird als Prüfprotokoll in der Task-Datei notiert – zusätzlich, nie anstelle automatischer Tests.

---

Pflege: Bei Änderungen an Testing-Suite oder -Strategie diese Datei sofort aktualisieren.
