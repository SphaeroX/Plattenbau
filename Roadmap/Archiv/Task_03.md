# Task_03: Durchstich: verlustfreier MKV-Export

> ## ⚠️ PFLICHT – BEVOR DU IRGENDETWAS ANDERES TUST
>
> 1. **Lies als Allererstes die Datei `AGENTS.md` im übergeordneten Ordner `Roadmap/`** (von hier: `../AGENTS.md`) und befolge sie strikt.
> 2. **Deine allererste Aktion** ist, diese Datei in `RUN_Task_03.md` umzubenennen, um den Task als laufend zu markieren. Das passiert **noch bevor irgendein Code geschrieben** wird.

## Ziel

Ausgewählte Titel einer analysierten Quelle können verlustfrei (Remux, `-c copy`) als MKV in einen gewählten Zielordner geschrieben werden, mit Fortschrittsbalken, Restzeitanzeige und Abbrechen. Damit existiert der erste vollständige Weg Quelle → Datei auf der Festplatte (Walking Skeleton), noch mit einfachen Dateinamen.

## Kontext & Abhängigkeiten

- **Voraussetzung:** Task_02 archiviert.
- **Relevantes Vorwissen:** Datenmodell `Quelle`/`Titel` und `analyze_source` aus Task_02; Prozess-Abstraktion aus Task_01.

## Umfang

**Gehört dazu:**

- Export-Modul, das für einen Titel einen FFmpeg-Aufruf baut (alle Video-/Ton-/Untertitelspuren und Kapitel kopieren, Sprach-Metadaten erhalten).
- Fortschritt: Auswertung von `-progress pipe:1` (out_time) gegen die Titeldauer → Prozent, Geschwindigkeit, Restzeit; als Tauri-Event an die GUI.
- Abbrechen: Prozess beenden, unvollständige Datei löschen.
- Zielordner-Auswahl in der GUI; vorläufiger Dateiname z. B. `<Quellname>_title<NN>.mkv`.
- Fehlerbehandlung: FFmpeg-Fehlerausgabe verständlich zusammenfassen, Ziel nicht beschreibbar, Ziel voll (einfache Erkennung).

**Gehört nicht dazu:**

- Benennung nach Episoden (Task_09), Spurenfilter (Task_11), Komprimierung (Task_12), Warteschlange (Task_13), Temp-Datei/Prüfsummen (Task_14).

## Umsetzungsschritte

1. [ ] Befehlsaufbau für den Remux als reine Funktion implementieren (testbar ohne Prozessstart).
2. [ ] Fortschrittsparser für `-progress`-Ausgabe testgetrieben implementieren.
3. [ ] Export-Job mit Start/Abbruch auf Basis der Prozess-Abstraktion implementieren.
4. [ ] Tauri-Commands `export_titles(...)`, `cancel_export(id)` und Fortschritts-Events bereitstellen.
5. [ ] GUI: Zielordner wählen, Button "Exportieren", Fortschrittsbalken mit Prozent/Restzeit, Abbrechen-Button, Ergebnis-/Fehlermeldung.
6. [ ] End-to-End mit synthetischen Fixtures prüfen.

## Tests

Alle Tests dieses Tasks werden permanent in `tests/` im Hauptverzeichnis des Projekts abgelegt (siehe `AGENTS.md`).

- Befehlsaufbau: erwartete Argumente (`-map 0`, `-c copy`, Kapitel/Metadaten) für Titel mit mehreren Spuren.
- Fortschrittsparser: Prozent und Restzeit aus Beispielausgaben; robust gegen unvollständige Zeilen.
- Integrationstest: Fixture-Video wird exportiert; ffprobe auf das Ergebnis zeigt gleiche Dauer (± 0,5 s), gleiche Spurenanzahl, Sprach-Tags und Kapitel.
- Abbruchtest: nach Abbruch existiert keine unvollständige Zieldatei.
- Vitest: Fortschrittskomponente reagiert auf Events, Abbrechen sendet Command.

## Akzeptanzkriterien

Der Task gilt erst als fertig, wenn alle Punkte erfüllt und durch Tests oder einen konkreten Befehl belegt sind:

- [ ] Ein in der GUI gewählter Titel wird als MKV im Zielordner erzeugt; Integrationstest belegt Dauer, Spuren und Kapitel.
- [ ] Der Fortschrittsbalken bewegt sich während des Exports und erreicht 100 %.
- [ ] Abbrechen hinterlässt keine Restdatei (Test).
- [ ] Alle Tests grün.

## Offene Fragen / Annahmen

- Keine.

## Notizen zu diesem Task

- Prüfprotokoll (manuell, 2026-11-27, `npm run tauri dev`): Ordner `tests/fixtures/generated/e2e/DOCTOR_WHO_S1_D1` (2 MKV) per Dialog gewählt → 2 Titel, 6-s-Titel als „Kurz“ abgewählt; manuell angehakt, Archiv-Ordner eingetragen, „Verlustfrei exportieren (2)“ → `DOCTOR_WHO_S1_D1_title01.mkv` (6,0 s, Ton ger/eng, UT ger) und `…title02.mkv` (120 s) geschrieben, Ergebnisliste angezeigt. Der Fortschrittsbalken war wegen der kurzen Testdateien nur kurz sichtbar; Verhalten ist per UI-Test belegt.

## Abschluss-Checkliste

Reihenfolge und Details stehen in `AGENTS.md`, Abschnitt "Abschluss- und Archivierungs-Workflow".

- [x] Alle Akzeptanzkriterien erfüllt, Tests liegen permanent in `tests/` und laufen grün
- [x] Abschnitt "Erkenntnisse für Folge-Agenten" unten ausgefüllt
- [x] Folge-Tasks und `Roadmap/README.md` geprüft und bei Bedarf angepasst
- [x] Datei ohne `RUN_` nach `Roadmap/Archiv/` verschoben

## Erkenntnisse für Folge-Agenten

- **Umgesetzt (und Abweichungen vom Plan):** Modul `plattenbau_core::export`: `remux_command` (`-map 0:v -map 0:a? -map 0:s? -map_chapters 0 -c copy -f matroska`, optional Zeitbereich mit Eingabe-`-ss` + `-t`), `ProgressParser` (`-progress pipe:1`), `run_export`, `summarize_ffmpeg_error` (deutsch, erkennt „voll“/„Berechtigung“), `sanitize_component`, `default_file_name`. Interne Helfer `base_args()`, `input_with_range()`, `run_ffmpeg_with_progress()` (prüft Zielordner, löscht Teil-Datei bei Fehler/Abbruch) sind `pub(crate)` und für Task_12 gedacht. Tauri: `export_titles` (sequenziell, Event `export-progress`), `cancel_export`. GUI: Ziel-Karte, `ExportProgress`, Export-Button, Ergebnisliste. Zeitbereich schon jetzt drin (ursprünglich für Task_08 geplant).
- **Learnings & Stolpersteine:** (1) Stream-Copy kann nur an Keyframes schneiden – Testvideos haben jetzt GOP 12 (Dateinamen-Präfix `g12_`); alte Fixtures ohne Präfix in `tests/fixtures/generated/` sind überflüssig. (2) Nach Kill hält FFmpeg die Datei kurz offen – Löschen mit kurzer Wiederholschleife. (3) `-ss` muss *nach* `-f dvdvideo -title N`, aber *vor* `-i` stehen. (4) Ein alter Vite-Prozess auf Port 1420 blockiert `tauri dev` („command-lock“) – Prozess über `netstat -ano | grep :1420` finden und beenden. (5) Computer-Use darf in Windows-Ordnerdialogen nicht tippen → Testdaten für E2E unter `tests/fixtures/generated/e2e/` ablegen und per Doppelklick navigieren.
- **Wichtige Entscheidungen und ihre Gründe:** `ExportJob { title, output, range }` als Einheit – Warteschlange (Task_13) und Zuordnung (Task_08) bauen Jobs. Fortschritt immer pro Datei; Batch-Fortschritt berechnet das Frontend aus `index/count`.
- **Auswirkungen auf Folge-Tasks:** Task_08: Teilung an Kapiteln = `ExportJob.range` mit Kapitel-Start/-Ende (schon getestet). Task_09: `default_file_name` durch Episoden-Benennung ersetzen; `sanitize_component` als Basis nutzen. Task_11: `remux_command` bekommt gezielte `-map`-Argumente statt `0:a?`/`0:s?`. Task_12: eigener `encode_command`, aber `run_ffmpeg_with_progress` wiederverwenden. Task_14: Temp-Datei + Umbenennen in `run_ffmpeg_with_progress` einbauen.
- **Hinweise zu Tests und Befehlen:** `tests/export_remux.rs` (Befehlsaufbau, Parser mit `tests/fixtures/ffmpeg/progress.txt`, echte Exporte, Abbruch, Zielfehler). UI: `tests/ui/ExportProgress.test.ts`.
