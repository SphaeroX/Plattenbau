# Task_16: Windows-Installer

> ## ⚠️ PFLICHT – BEVOR DU IRGENDETWAS ANDERES TUST
>
> 1. **Lies als Allererstes die Datei `AGENTS.md` im übergeordneten Ordner `Roadmap/`** (von hier: `../AGENTS.md`) und befolge sie strikt.
> 2. **Deine allererste Aktion** ist, diese Datei in `RUN_Task_16.md` umzubenennen, um den Task als laufend zu markieren. Das passiert **noch bevor irgendein Code geschrieben** wird.

## Ziel

Plattenbau lässt sich auf einem Windows-Rechner per Installer installieren und sofort nutzen: FFmpeg/ffprobe sind mitgeliefert, Lizenzhinweise (FFmpeg, TMDB-Attribution, Rust-/npm-Abhängigkeiten) sind enthalten, und ein Rauchtest auf einem frischen System ist dokumentiert.

## Kontext & Abhängigkeiten

- **Voraussetzung:** Task_15 archiviert.
- **Relevantes Vorwissen:** FFmpeg-Build-Herkunft und -Lizenz aus Task_01, Sidecar-Lokalisierung aus Task_01, "Über"-Ansicht aus Task_15.

## Umfang

**Gehört dazu:**

- Tauri-Bundle (NSIS oder MSI) mit FFmpeg/ffprobe als Sidecar (`externalBin`).
- Lizenzdateien: FFmpeg (GPL bei GPL-Build → Quellcode-Hinweis), Drittanbieter-Lizenzen (z. B. via `cargo-about`/`license-checker`).
- App-Icon, Name, Version, Startmenüeintrag; Deinstallation entfernt Programm, nicht aber Archiv oder Einstellungen (Nachfrage optional).
- Build-Skript/Befehl dokumentiert in README.
- Rauchtest-Protokoll: Installation auf sauberem Windows (VM oder zweiter Rechner), Start, FFmpeg erkannt, Fixture-Export, Deinstallation.

**Gehört nicht dazu:**

- Code-Signierung mit kostenpflichtigem Zertifikat, Auto-Update, Microsoft Store.

## Umsetzungsschritte

1. [ ] Bundle-Konfiguration inkl. Sidecar einrichten.
2. [ ] Sidecar-Lokalisierung im installierten Zustand prüfen (Test des Pfadauflösers für den Bundle-Fall).
3. [ ] Lizenzsammlung automatisieren und in Bundle aufnehmen.
4. [ ] Installer bauen; Build-Befehl in README dokumentieren.
5. [ ] Rauchtest durchführen und protokollieren.
6. [ ] SmartScreen-Hinweis (unsigniert) für den Nutzer in README dokumentieren.

## Tests

Alle Tests dieses Tasks werden permanent in `tests/` im Hauptverzeichnis des Projekts abgelegt (siehe `AGENTS.md`).

- Pfadauflösung: Sidecar wird im Bundle-Layout gefunden (Test mit nachgebildeter Ordnerstruktur).
- Build-Prüfung: Installer-Artefakt existiert und enthält ffmpeg.exe/ffprobe.exe sowie Lizenzdateien (Skript-Test).
- Manueller Rauchtest (protokolliert).

## Akzeptanzkriterien

Der Task gilt erst als fertig, wenn alle Punkte erfüllt und durch Tests oder einen konkreten Befehl belegt sind:

- [ ] Installer-Datei wird mit dem dokumentierten Befehl erzeugt.
- [ ] Auf einem frischen System startet die App nach Installation und zeigt "FFmpeg gefunden, DVD-Lesen verfügbar" (Protokoll).
- [ ] Alle Tests grün.

## Offene Fragen / Annahmen

- Ob eine saubere Windows-VM zur Verfügung steht, ist offen; alternativ zweiter Rechner oder neues Benutzerkonto.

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
