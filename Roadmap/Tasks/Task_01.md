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
