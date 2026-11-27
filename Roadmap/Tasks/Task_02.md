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

- **Test-DVD-Struktur:** Wie wird eine echte, ungeschützte `VIDEO_TS`-Struktur für Tests erzeugt? Optionen: `dvdauthor` (Windows-Build) im Fixture-Generator, oder der Nutzer stellt eine selbst gebrannte DVD/einen `VIDEO_TS`-Ordner bereit. Vor der Umsetzung beim Nutzer nachfragen, falls `dvdauthor` nicht praktikabel ist.
- Schwellwerte der Heuristik sind Annahmen und sollen später in den Einstellungen (Task_15) änderbar sein.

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
