# Task_02: Quelle analysieren

> ## ⚠️ PFLICHT – BEVOR DU IRGENDETWAS ANDERES TUST
>
> 1. **Lies als Allererstes die Datei `AGENTS.md` im übergeordneten Ordner `Roadmap/`** (von hier: `../AGENTS.md`) und befolge sie strikt.
> 2. **Deine allererste Aktion** ist, diese Datei in `RUN_Task_02.md` umzubenennen, um den Task als laufend zu markieren. Das passiert **noch bevor irgendein Code geschrieben** wird.

## Ziel

Der Nutzer kann in der GUI einen Quellordner wählen (`VIDEO_TS`-Struktur, ISO-Datei oder Ordner mit MKV-Dateien), und Plattenbau listet alle Titel mit Laufzeit, Kapitelanzahl, Ton- und Untertitelspuren (inkl. Sprache) auf. Offensichtlich unwichtige Titel (sehr kurz, Duplikate gleicher Laufzeit/Kapitelstruktur) werden markiert. Das ist die Grundlage für Export und Episodenzuordnung.

## Kontext & Abhängigkeiten

- **Voraussetzung:** Task_01 archiviert.
- **Relevantes Vorwissen:** Prozess-Abstraktion und FFmpeg-Fähigkeitsabfrage aus Task_01; Erkenntnisse aus `Roadmap/Archiv/Task_01.md`, insbesondere ob der `dvdvideo`-Demuxer verfügbar ist.

## Umfang

**Gehört dazu:**

- Einheitliches Datenmodell `Quelle` → `Titel` (Index, Dauer, Kapitel mit Zeitstempeln, Video-Infos wie Auflösung/Seitenverhältnis/Bildrate/Interlacing, Tonspuren, Untertitelspuren mit Sprache und Typ).
- Quelltyp-Erkennung: `VIDEO_TS`-Ordner, Ordner mit `VIDEO_TS`-Unterordner, ISO-Datei, Ordner mit MKV-Dateien.
- Analyse per ffprobe (bei DVD über `dvdvideo`-Demuxer pro Titel), parallelisiert wo sinnvoll.
- Heuristik zum Markieren: Titel unter einer Mindestdauer (Standard z. B. 2 Minuten), Duplikate (gleiche Dauer ± 1 s und gleiche Kapitelanzahl), "Play-All"-Titel (Dauer ≈ Summe anderer Titel).
- GUI: Ordner-Auswahldialog und Titeltabelle mit Checkboxen; markierte Titel standardmäßig abgewählt.

**Gehört nicht dazu:**

- Laufwerke/Disc-Einlegen (Task_04).
- Export (Task_03), Metadaten (Task_05ff.).
- Endgültige Spurenauswahl (Task_11) – hier nur Anzeige.

## Umsetzungsschritte

1. [ ] Datenmodell und Parser für ffprobe-JSON (`-show_streams -show_chapters -show_format -of json`) testgetrieben implementieren.
2. [ ] Quelltyp-Erkennung implementieren.
3. [ ] Für DVD-Quellen Titel aufzählen und pro Titel analysieren; Laufzeit aus der DVD-Struktur bevorzugen.
4. [ ] Test-DVD-Struktur bereitstellen (siehe offene Fragen) und Fixture-Generator ggf. erweitern.
5. [ ] Markierungsheuristik implementieren.
6. [ ] Tauri-Command `analyze_source(path)` mit Fortschritt/Abbruch bereitstellen.
7. [ ] Svelte-Ansicht: Quelle wählen, Analyse läuft (Spinner), Titeltabelle anzeigen.

## Tests

Alle Tests dieses Tasks werden permanent in `tests/` im Hauptverzeichnis des Projekts abgelegt (siehe `AGENTS.md`).

- ffprobe-JSON-Parser mit gespeicherten Beispielausgaben (DVD-Titel, MKV): Dauer, Kapitel, Sprachen korrekt.
- Quelltyp-Erkennung für alle vier Fälle sowie für einen ungültigen Ordner (verständlicher Fehler).
- Markierungsheuristik: kurze Titel, Duplikate und Play-All-Titel werden erkannt, normale Episoden nicht.
- Integrationstest mit synthetischen MKV-Fixtures; mit Test-DVD-Struktur, sofern verfügbar.
- Vitest: Titeltabelle rendert Daten, markierte Titel sind abgewählt.

## Akzeptanzkriterien

Der Task gilt erst als fertig, wenn alle Punkte erfüllt und durch Tests oder einen konkreten Befehl belegt sind:

- [ ] Ein Ordner mit MKV-Fixtures wird vollständig und korrekt aufgelistet (Test belegt das).
- [ ] Ein `VIDEO_TS`-Ordner wird mit Titeln, Laufzeiten und Sprachen gelistet (Test mit Test-DVD-Struktur oder dokumentierte manuelle Prüfung, falls keine erzeugt werden konnte).
- [ ] Ungültige Quellen liefern eine verständliche Meldung, kein Absturz.
- [ ] Alle Tests grün.

## Offene Fragen / Annahmen

- **Stand nach Task_01:** Der `dvdvideo`-Demuxer ist in der FFmpeg-Build vorhanden (bestätigt). `tests/common::generate_video()` erzeugt bereits MPEG-2-Programmströme (`container: "mpg"`) – Grundlage für eine Test-`VIDEO_TS`.
- **Test-DVD-Struktur:** Wie wird eine echte, ungeschützte `VIDEO_TS`-Struktur für Tests erzeugt? Optionen: `dvdauthor` (Windows-Build) im Fixture-Generator, oder der Nutzer stellt eine selbst gebrannte DVD/einen `VIDEO_TS`-Ordner bereit. Vor der Umsetzung beim Nutzer nachfragen, falls `dvdauthor` nicht praktikabel ist.
- Schwellwerte der Heuristik sind Annahmen und sollen später in den Einstellungen (Task_15) änderbar sein.

## Notizen zu diesem Task

- Nutzerentscheidung (2026-11-27): kein dvdauthor/WSL – DVD-Pfad wird mit nachgebauter `VIDEO_TS.IFO` (`tests/fixtures/dvd/vmg_7_titles.ifo`) und realistischer ffprobe-Antwort (`tests/fixtures/ffprobe/dvd_title.json`) getestet; echte DVD folgt manuell.
- Prüfprotokoll: MKV-Ordner mit echtem ffprobe automatisch getestet (`analyzes_real_mkv_folder_with_ffprobe`). **Offen:** manuelle Prüfung mit einem echten, ungeschützten `VIDEO_TS`-Ordner (kein Testmaterial vorhanden) – beim Nutzer nachholen.

## Abschluss-Checkliste

Reihenfolge und Details stehen in `AGENTS.md`, Abschnitt "Abschluss- und Archivierungs-Workflow".

- [x] Alle Akzeptanzkriterien erfüllt, Tests liegen permanent in `tests/` und laufen grün
- [x] Abschnitt "Erkenntnisse für Folge-Agenten" unten ausgefüllt
- [x] Folge-Tasks und `Roadmap/README.md` geprüft und bei Bedarf angepasst
- [x] Datei ohne `RUN_` nach `Roadmap/Archiv/` verschoben

## Erkenntnisse für Folge-Agenten

- **Umgesetzt (und Abweichungen vom Plan):** Modul `plattenbau_core::source` (`mod.rs`, `probe.rs`, `flags.rs`): `detect_source`, `read_title_count` (TT_SRPT aus `VIDEO_TS.IFO`), `probe_command`/`parse_probe`, `normalize_lang` (→ ISO 639-2/B), `analyze_source` (Fortschritt-Callback + `CancelToken`), `flag_titles` (Short < 120 s, Duplicate ±1 s + gleiche Kapitelzahl, PlayAll per Teilsummen-Suche ±2 %). ISO-Titel werden durchprobiert, bis ein Titel fehlt. Tauri: `analyze_source` (async, `spawn_blocking`, Event `analyze-progress`), `cancel_analyze`; Plugin `tauri-plugin-dialog`. Frontend: App-Gerüst mit `Sidebar`, Seite `pages/NewDisc.svelte`, `TitleTable`, `format.ts`, globaler Zustand `session.svelte.ts`.
- **Learnings & Stolpersteine:** (1) Vitest ohne `globals` räumt nicht auf → `tests/ui/setup.ts` mit `cleanup()`. (2) Komponenten mit `$bindable`-Props im Test nur mit echtem `$state` testbar → Testdatei `*.svelte.test.ts` nennen. (3) In Git-Bash brechen Heredocs mit bestimmtem JS/TS-Inhalt ab – Dateien lieber mit dem Write-Tool anlegen. (4) Sprachen in ffprobe-Ausgaben können 2- oder 3-stellig sein → immer `normalize_lang`.
- **Wichtige Entscheidungen und ihre Gründe:** `TitleInput` (`dvdTitle{path,title}` | `file{path}`) adressiert jede Quelle für FFmpeg einheitlich: `input.input_args(with_i)` liefert `-f dvdvideo -title N [-i] <pfad>`. Stream-Indizes (`streamIndex`) beziehen sich auf die Eingabe und sind für `-map 0:N` gedacht. Nicht lesbare DVD-Titel werden als Warnung gesammelt, nicht als Fehler. Kopierschutz: einfache Erkennung über stderr (`encrypted`, `libdvdcss`, `scrambled`) → `SourceError::CopyProtected`.
- **Auswirkungen auf Folge-Tasks:** Task_03 exportiert über `title.input.input_args(true)`. Task_04 kann `analyze_source` mit Laufwerkspfad (`E:\`) aufrufen – Pfadform für libdvdread unter Windows noch unbestätigt; Kopierschutz-Klassifikation dort verfeinern (`looks_copy_protected` in `source/mod.rs`). Task_08 nutzt `Title.chapters` für Teilung. Task_11 nutzt `audio`/`subtitles` mit `streamIndex`. Task_15: `FlagRules` konfigurierbar machen.
- **Hinweise zu Tests und Befehlen:** Neue Testdateien `tests/source_detect.rs`, `tests/source_probe.rs` (enthält `FakeProbe`-Runner für DVD-Titel), `tests/title_flags.rs`; UI `tests/ui/format.test.ts`, `tests/ui/TitleTable.svelte.test.ts`.
