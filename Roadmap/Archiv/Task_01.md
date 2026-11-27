# Task_01: Projektgerüst & FFmpeg-Anbindung

> ## ⚠️ PFLICHT – BEVOR DU IRGENDETWAS ANDERES TUST
>
> 1. **Lies als Allererstes die Datei `AGENTS.md` im übergeordneten Ordner `Roadmap/`** (von hier: `../AGENTS.md`) und befolge sie strikt.
> 2. **Deine allererste Aktion** ist, diese Datei in `RUN_Task_01.md` umzubenennen, um den Task als laufend zu markieren. Das passiert **noch bevor irgendein Code geschrieben** wird.

## Ziel

Ein lauffähiges, leeres Tauri-Programm mit Rust-Kern und Svelte-Oberfläche existiert, die Test-Suite läuft, und der Kern kann die mitgelieferte ffmpeg/ffprobe finden, starten und ihre Fähigkeiten (insbesondere DVD-Lesefähigkeit über den `dvdvideo`-Demuxer) auslesen. Das ist das Fundament, auf dem alle weiteren Tasks aufbauen, und klärt früh das größte technische Risiko: ob FFmpeg DVD-Strukturen unter Windows lesen kann.

## Kontext & Abhängigkeiten

- **Voraussetzung:** Keine (erster Task).
- **Relevantes Vorwissen:** `Roadmap/README.md` Abschnitt "Taskübergreifende Entwicklungsinfos" (Stack-Entscheidungen). Es gibt noch keinen Code. Projekt-Setup ist erledigt: Root-`AGENTS.md`, `docs/` (insbesondere `docs/architecture.md` Abschnitt "Erster Implementierungsschritt", `docs/testing.md`, `docs/design.md`), `package.json` mit Vitest/Prettier, `vitest.config.ts`, `rust-toolchain.toml`, `rustfmt.toml`. Beim Scaffolding diese Dateien zusammenführen, nicht überschreiben.

## Umfang

**Gehört dazu:**

- Cargo-Projekt so anlegen, dass die Projektwurzel ein Cargo-Paket (bzw. Workspace mit Root-Paket) ist und Integrationstests in `tests/*.rs` im Hauptverzeichnis laufen; Kernlogik in einer eigenen Library-Crate (z. B. `plattenbau-core`), getrennt von der Tauri-Hülle.
- Tauri v2 + Svelte + TypeScript Grundgerüst; Fenster mit Titel "Plattenbau" und einer Statusseite.
- Vitest einrichten, Tests unter `tests/ui/` (Konfiguration per `include`).
- FFmpeg-Lokalisierung: Sidecar-Pfad neben der .exe, überschreibbar per Einstellung/Umgebungsvariable; Version und Fähigkeiten ermitteln (`-version`, `-demuxers`, `-encoders`, `-hwaccels`).
- Abstraktion für externe Prozesse (Start, stdout/stderr lesen, Abbruch), damit spätere Tasks sie wiederverwenden und in Tests mocken können.
- Fixture-Generator: Hilfsfunktion/Skript, das mit FFmpeg kurze synthetische Testvideos erzeugt (z. B. `testsrc` + Sinuston, 2 Tonspuren mit Sprach-Tags, Kapitel), abgelegt unter `tests/fixtures/` (generiert, nicht eingecheckt, falls später Git).
- Statusseite in der GUI zeigt gefundene FFmpeg-Version und ob DVD-Lesen (`dvdvideo`) verfügbar ist.

**Gehört nicht dazu:**

- Analyse echter Quellen (Task_02), Export (Task_03), Laufwerke (Task_04).
- Installer/Bundle (Task_16) – hier genügt, dass FFmpeg aus einem konfigurierten Pfad gefunden wird.
- Einstellungsseite (Task_15) – für den FFmpeg-Pfad reicht vorerst Konfigurationsdatei oder Umgebungsvariable.

## Umsetzungsschritte

1. [ ] Rust-Toolchain, Node und Tauri-Voraussetzungen prüfen; Versionen in den Notizen festhalten.
2. [ ] Projektstruktur anlegen (Root-Paket + Core-Crate + Tauri-App + Svelte-Frontend) und `cargo test` sowie Vitest lauffähig machen.
3. [ ] Eine geeignete Windows-FFmpeg-Build (≥ 7.1, mit libdvdnav/libdvdread, ohne libdvdcss) auswählen, Herkunft und Lizenz (GPL/LGPL) in den Notizen festhalten und lokal (nicht im Code-Repo) ablegen.
4. [ ] Modul zur FFmpeg-Lokalisierung und Fähigkeitsabfrage implementieren (testgetrieben).
5. [ ] Prozess-Abstraktion mit Abbruchmöglichkeit implementieren.
6. [ ] Fixture-Generator implementieren und in Tests nutzen.
7. [ ] Tauri-Command bereitstellen, der FFmpeg-Status liefert; Statusseite in Svelte anzeigen.
8. [ ] Exakte Testbefehle (alle Tests, einzelner Test, nur UI) und Startbefehl der App in `Roadmap/README.md` eintragen.

## Tests

Alle Tests dieses Tasks werden permanent in `tests/` im Hauptverzeichnis des Projekts abgelegt (siehe `AGENTS.md`).

- Lokalisierung: findet FFmpeg im konfigurierten Pfad; liefert verständlichen Fehler, wenn nicht vorhanden.
- Fähigkeitsparser: erkennt aus echter bzw. aufgezeichneter `-demuxers`/`-encoders`-Ausgabe, ob `dvdvideo`, `libx265`, `hevc_nvenc` usw. verfügbar sind (Parser mit gespeicherter Beispielausgabe testen).
- Prozess-Abstraktion: Prozess kann gestartet und abgebrochen werden; Exit-Code und stderr werden geliefert.
- Fixture-Generator erzeugt eine Datei mit erwarteter Dauer und zwei Tonspuren (per ffprobe geprüft).
- Vitest: Statuskomponente zeigt Version bzw. Fehlermeldung je nach gemocktem Command-Ergebnis.

## Akzeptanzkriterien

Der Task gilt erst als fertig, wenn alle Punkte erfüllt und durch Tests oder einen konkreten Befehl belegt sind:

- [ ] `cargo test` und der Vitest-Befehl laufen grün; die Befehle stehen in `Roadmap/README.md`.
- [ ] Die App startet im Dev-Modus und zeigt die FFmpeg-Version sowie "DVD-Lesen verfügbar: ja/nein".
- [ ] Fehlt FFmpeg, zeigt die App eine verständliche Meldung statt abzustürzen (Test belegt den Fehlerpfad).
- [ ] Integrationstests liegen in `tests/` im Hauptverzeichnis, UI-Tests in `tests/ui/`.

## Offene Fragen / Annahmen

- **Annahme:** Svelte + TypeScript als Frontend. Falls Gründe dagegen sprechen, Entscheidung in README dokumentieren.
- Welche FFmpeg-Build-Quelle genau verwendet wird, ist offen. Enthält keine verfügbare Build den `dvdvideo`-Demuxer, Alternativen prüfen (z. B. libdvdread über Rust-FFI ohne libdvdcss) und Task_02 entsprechend anpassen.
- Rust-Edition/MSRV wird in diesem Task festgelegt und in README notiert.

## Notizen zu diesem Task

- Prüfprotokoll (manuell, 2026-11-27): `npm run tauri dev` startet die App; Statusseite zeigt „9.1-full_build-www.gyan.dev“, „DVD-Lesen verfügbar: ja“ und Hardware-Encoder `hevc_nvenc, h264_nvenc, hevc_amf, h264_amf, hevc_qsv, h264_qsv` (Screenshot geprüft). Im Browser ohne Tauri zeigt die Seite den Fehler sauber als Meldung.
- Werkzeugversionen: rustc/cargo 1.99.1, Node 26.13, npm 11.20, Tauri CLI 2.12, Svelte 5.59, Vite 8.4, Vitest 5.1, TypeScript 6.0, MSVC Build Tools 18.

## Abschluss-Checkliste

Reihenfolge und Details stehen in `AGENTS.md`, Abschnitt "Abschluss- und Archivierungs-Workflow".

- [x] Alle Akzeptanzkriterien erfüllt, Tests liegen permanent in `tests/` und laufen grün
- [x] Abschnitt "Erkenntnisse für Folge-Agenten" unten ausgefüllt
- [x] Folge-Tasks und `Roadmap/README.md` geprüft und bei Bedarf angepasst
- [x] Datei ohne `RUN_` nach `Roadmap/Archiv/` verschoben

## Erkenntnisse für Folge-Agenten

- **Umgesetzt (und Abweichungen vom Plan):** Workspace mit Root-Paket `plattenbau-core` (Quellen `core/src/`, nicht `src/`, weil `src/` das Svelte-Frontend ist) und Mitglied `src-tauri` (`plattenbau-app`). Module `process` (`ProcessRunner`-Trait, `SystemRunner`, `CommandSpec`, `CancelToken`, `ProcessOutput`) und `ffmpeg` (`locate`, `Capabilities`, `probe_capabilities`, `status`). Tauri-Command `ffmpeg_status`. Svelte-Komponente `FfmpegStatus`. Statt eines Fixture-„Skripts“ gibt es `tests/common/mod.rs` mit `VideoSpec`/`generate_video()` (Cache in `tests/fixtures/generated/`, ignoriert). Zusätzlich `scripts/fetch-ffmpeg.ps1`.
- **Learnings & Stolpersteine:** (1) `cargo test` ohne `--workspace` testet nur den Core – Tauri-App wird dann gar nicht kompiliert. (2) `tauri dev` baute endlos neu (beobachtet die Wurzel, sogar `desktop.ini`) → `.taurignore` angelegt. (3) Prozess-Abbruch: Nach `kill` nie auf die Pipes warten – Enkelprozesse (z. B. über `cmd /C`) halten sie offen. (4) svelte-check 4 verlangt TypeScript ≤ 6. (5) Windows-`tar` aus Git-Bash kann kein 7z – `C:\Windows\System32	ar.exe` schon. (6) `ffmpeg -encoders` listet NVENC/AMF/QSV immer, unabhängig von der Hardware – Verfügbarkeit nur per Probe-Encode feststellbar (Task_12).
- **Wichtige Entscheidungen und ihre Gründe:** FFmpeg = gyan.dev release-full 9.1 (GPL v3, libdvdnav/libdvdread, ohne libdvdcss), weil sie den `dvdvideo`-Demuxer enthält. `ProcessRunner::spawn` ist blockierend und streamt stdout zeilenweise in einen Callback – einfach zu mocken; Aufrufer starten ihn bei Bedarf in einem eigenen Thread. Fehlermeldungen der Core-Fehler sind deutsch (nutzersichtbar).
- **Auswirkungen auf Folge-Tasks:** Task_02 kann den `dvdvideo`-Demuxer direkt nutzen (`ffprobe -f dvdvideo -title N …`). `generate_video()` kann MPEG-2 (`container: "mpg"`) und interlaced erzeugen; für echte `VIDEO_TS`-Strukturen fehlt weiterhin ein Werkzeug (dvdauthor). Task_03 nutzt `ProcessRunner::spawn` + `CancelToken` für Fortschritt/Abbruch. Task_16: `externalBin` ist bereits in `tauri.conf.json` eingetragen; Binaries kommen über `scripts/fetch-ffmpeg.ps1`.
- **Hinweise zu Tests und Befehlen:** Alle Befehle stehen in der Root-`AGENTS.md` und `docs/testing.md`. Test-Helfer: `mod common;` → `common::ffmpeg_paths()`, `generate_video(&VideoSpec{..})`, `ffprobe_json()`, `stream_langs()`, `duration_secs()`, `scratch_dir()`. Prozess-Fake-Beispiel: `tests/ffmpeg_status.rs`. UI-Tests: `tests/ui/*.test.ts`, Komponenten mit `render(Comp, props)`.
