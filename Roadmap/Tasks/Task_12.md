# Task_12: Komprimierte Profile

> ## ⚠️ PFLICHT – BEVOR DU IRGENDETWAS ANDERES TUST
>
> 1. **Lies als Allererstes die Datei `AGENTS.md` im übergeordneten Ordner `Roadmap/`** (von hier: `../AGENTS.md`) und befolge sie strikt.
> 2. **Deine allererste Aktion** ist, diese Datei in `RUN_Task_12.md` umzubenennen, um den Task als laufend zu markieren. Das passiert **noch bevor irgendein Code geschrieben** wird.

## Ziel

Neben dem verlustfreien Remux kann der Nutzer komprimiert exportieren: H.265/HEVC oder H.264, Container MKV oder MP4, in den Stufen Hoch/Mittel/Klein. Plattenbau erkennt verfügbare Hardware-Encoder (NVIDIA NVENC, AMD AMF, Intel QSV) automatisch, fällt sonst auf CPU (x265/x264) zurück, deinterlaced PAL-Material und zeigt vorab eine Größenschätzung.

## Kontext & Abhängigkeiten

- **Voraussetzung:** Task_11 archiviert.
- **Relevantes Vorwissen:** Encoder-Liste aus der Fähigkeitsabfrage (Task_01), Befehlsaufbau (Task_03/11), Interlacing-Info (Task_02). README-Hinweise zu MP4-Untertiteln und Interlacing.

## Umfang

**Gehört dazu:**

- Profilmodell: Codec, Container, Stufe, Encoder (auto/konkret), Audio-Behandlung (Kopieren bei MKV; AAC bei MP4, falls Quellcodec inkompatibel), Deinterlacing (auto/an/aus).
- Qualitätsstufen je Encoder auf vergleichbare Werte abbilden (z. B. x265 CRF 20/23/26, NVENC CQ entsprechend); Werte als Startannahme, im Test nachjustierbar.
- Hardware-Erkennung: Encoder in FFmpeg vorhanden *und* funktionsfähig (kurzer Probe-Encode); Ergebnis zwischenspeichern.
- Deinterlacing: `bwdif` bei interlaced erkannten Quellen; DVD-Seitenverhältnis (anamorph 16:9) korrekt erhalten (SAR/DAR).
- MP4: Hinweis, dass DVD-Untertitel (dvd_subtitle) nicht übernommen werden; Option "Untertitel einbrennen" für eine gewählte Spur (forced).
- Größenschätzung aus Dauer und Stufe; GUI-Auswahl der Profile.

**Gehört nicht dazu:**

- Feinabstimmung pro Titel, Zweipass-Encoding, Auflösungsänderung/Upscaling.

## Umsetzungsschritte

1. [ ] Profilmodell und Befehlsaufbau für alle Kombinationen testgetrieben implementieren.
2. [ ] Hardware-Encoder-Erkennung mit Probe-Encode implementieren.
3. [ ] Deinterlacing und Seitenverhältnis-Behandlung implementieren.
4. [ ] MP4-Untertitel-Regeln und Einbrennen implementieren.
5. [ ] Fortschritt aus Task_03 für Encode-Jobs wiederverwenden (inkl. fps/Geschwindigkeit).
6. [ ] GUI: Profilwahl mit verständlichen Bezeichnungen ("Archiv verlustfrei", "Hohe Qualität H.265" …) und Größenschätzung.
7. [ ] Manuelle Qualitätsprüfung an einer echten Episode je Stufe protokollieren (Größe, Dauer, Sichtprüfung).

## Tests

Alle Tests dieses Tasks werden permanent in `tests/` im Hauptverzeichnis des Projekts abgelegt (siehe `AGENTS.md`).

- Befehlsaufbau: erwartete Argumente für jede Kombination Codec × Container × Encoder.
- Encoder-Auswahl: bei fehlgeschlagenem Probe-Encode wird auf CPU zurückgefallen.
- Integrationstest: Fixture (interlaced erzeugt, anamorph) wird mit x265/MKV und x264/MP4 kodiert; ffprobe zeigt korrekten Codec, progressive Ausgabe, korrektes DAR, passende Tonspuren.
- MP4 ohne Untertitel bzw. mit eingebranntem Untertitel; keine dvd_subtitle-Spur in MP4.

## Akzeptanzkriterien

Der Task gilt erst als fertig, wenn alle Punkte erfüllt und durch Tests oder einen konkreten Befehl belegt sind:

- [ ] Alle sechs Kombinationen erzeugen abspielbare Dateien aus Fixtures (Integrationstest, CPU-Encoder).
- [ ] Auf dem Nutzerrechner wird ein verfügbarer Hardware-Encoder erkannt oder sauber auf CPU zurückgefallen (Protokoll in Notizen).
- [ ] Alle Tests grün.

## Offene Fragen / Annahmen

- Welche GPU der Nutzer hat, ist unbekannt – deshalb Auto-Erkennung; manuelle Prüfung zeigt, was vorhanden ist.
- Konkrete CRF/CQ-Werte sind Annahmen und dürfen nach der Qualitätsprüfung angepasst werden (Entscheidung in README festhalten).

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
