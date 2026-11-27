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
