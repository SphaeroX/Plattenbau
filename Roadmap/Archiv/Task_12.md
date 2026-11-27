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

- **Stand nach Task_03:** `export::run_ffmpeg_with_progress` und `input_with_range` wiederverwenden; nur der Befehlsaufbau ist neu.
- Erkenntnis aus Task_01: `ffmpeg -encoders` listet NVENC/AMF/QSV immer – die Liste sagt nichts über vorhandene Hardware; nur der Probe-Encode zählt.
- Welche GPU der Nutzer hat, ist unbekannt – deshalb Auto-Erkennung; manuelle Prüfung zeigt, was vorhanden ist.
- Konkrete CRF/CQ-Werte sind Annahmen und dürfen nach der Qualitätsprüfung angepasst werden (Entscheidung in README festhalten).

## Notizen zu diesem Task

- Prüfprotokoll Hardware (2026-11-27): NVIDIA GeForce RTX 4080 Laptop GPU. Probe-Encodes: `hevc_nvenc` OK, `h264_nvenc` OK, `hevc_qsv` OK (Intel-iGPU), `hevc_amf` scheitert → Erkennung liefert `[nvenc, qsv]`, „Automatisch“ wählt NVENC. Test `detected_hardware_encoder_produces_a_file_when_present` hat mit NVENC eine HEVC-Datei erzeugt.
- Qualitätsprüfung mit echter DVD-Episode (Größe/Sichtprüfung je Stufe) steht aus – kein Material. Die CRF/CQ-Werte sind Startwerte (x265 20/23/26, x264 19/21/24, NVENC/QSV/AMF 22/26/30, H.264-HW 20/23/27).

## Abschluss-Checkliste

Reihenfolge und Details stehen in `AGENTS.md`, Abschnitt "Abschluss- und Archivierungs-Workflow".

- [x] Alle Akzeptanzkriterien erfüllt, Tests liegen permanent in `tests/` und laufen grün
- [x] Abschnitt "Erkenntnisse für Folge-Agenten" unten ausgefüllt
- [x] Folge-Tasks und `Roadmap/README.md` geprüft und bei Bedarf angepasst
- [x] Datei ohne `RUN_` nach `Roadmap/Archiv/` verschoben

## Erkenntnisse für Folge-Agenten

- **Umgesetzt (und Abweichungen vom Plan):** `plattenbau_core::encode`: `OutputProfile{codec, container, quality, encoder, deinterlace, burn_forced}`, `encoder_name`, `detect_hw_encoders` (Probe-Encode je NVENC/QSV/AMF), `choose_encoder` (Auto: NVENC > QSV > AMF > CPU; nicht verfügbare Wahl → CPU), `encode_command` (Deinterlacing `bwdif` bei `interlaced` oder „An“; MKV: Ton/UT kopieren; MP4: AAC 192k/384k, Bild-UT raus, Text-UT → `mov_text`, `+faststart`; Einbrennen per `-filter_complex [0:v:0][0:N]overlay…[v]`), `estimate_size_mb`, `run_encode`. SAR/DAR bleiben erhalten (getestet: 720×576 anamorph → DAR 16:9). Tauri: `export_plan` nimmt `profile` (`null` = Remux), Endung `mkv`/`mp4` folgt dem Container; Encoder-Erkennung einmal pro Sitzung (`AppState.hw_encoders`); Commands `encoder_info`, `estimate_size`. GUI: `ProfilePicker` (Karten Verlustfrei/H.265 empfohlen/H.264 MP4, Stufen, Encoder-Anzeige, MP4-Hinweis + Einbrennen, Größe) auf „Ausgabe“; Standardprofil H.265·MKV·Hoch (`profiles.ts::DEFAULT_PROFILE`, `session.profile`).
- **Learnings & Stolpersteine:** FFmpeg 9 kennt `-top` nicht mehr → Testvideos interlaced per `-vf setfield=tff` + `-x264-params interlaced=1:tff=1`. `ffmpeg -encoders` listet alle HW-Encoder – nur der Probe-Encode zählt. QSV braucht `-pix_fmt nv12`.
- **Wichtige Entscheidungen und ihre Gründe:** Encode und Remux teilen `run_ffmpeg_with_progress` und `stream_args`; `ExportJob` bleibt unverändert, das Profil wird separat übergeben. MP4-Ton immer AAC (AC3/MP2/DTS in MP4 ist bei vielen Geräten problematisch).
- **Auswirkungen auf Folge-Tasks:** Task_13: Warteschlangen-Job speichert `profile` mit; Einlesen (Disc → Arbeitsordner, Remux) und Kodieren (Profil) sind getrennte Phasen. Task_15: Standardprofil in den Einstellungen; Encoder-Wahl manuell änderbar.
- **Hinweise zu Tests und Befehlen:** `tests/encode.rs` (Befehlsaufbau, Fake-Probe, echte x265/x264-Encodes, HW-Test passt sich an die Maschine an), `tests/ui/ProfilePicker.svelte.test.ts`.
