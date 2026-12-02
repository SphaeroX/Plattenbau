# Task_33 – Rettungsexport mit Segment-Neustart (Rettungsmodus, Stufe 2)

## Ziel

Ein Titel mit Lesefehlern wird trotzdem archiviert: Plattenbau springt hinter
jede Fehlstelle, liest weiter und fügt die Teilstücke verlustfrei zusammen.
Bildfehler und kurze Aussetzer sind erlaubt, ein Abbruch nicht. Der Nutzer sieht
genau, welche Stellen fehlen.

## Hintergrund

- Empfehlung der Recherche (2026-12-02): Neustart von FFmpeg mit `-ss` hinter
  der Fehlstelle, Teile per concat-Demuxer `-c copy` verbinden. Kein
  Low-Level-Code, gleich für DVD und Blu-ray; Entschlüsselung, Spuren und
  Kapitel bleiben wie bisher.
- `dvdvideo` unterstützt Seek (`dvdvideo_read_seek` → `dvdnav_time_search`),
  warnt aber vor ungenauen Zeitstempeln; `bluray:` seekt über libbluray.
- Verlust: Sekunden pro Fehlstelle statt einzelner Sektoren. Reicht das bei
  echten Discs nicht, folgt Task_34 (sektorgenau).

## Abhängigkeiten

- Task_32 (Lesefehler erkennen, `Job.rescue`).

## Umsetzung (TDD)

1. `core/src/rescue.rs`, reine Logik:
   - `SKIPS = [2, 5, 15, 60, 300]` s; `next_start(gap_start, failures)`.
   - `RescueReport { gaps: Vec<(f64, f64)>, lost_secs, percent }` mit
     `summary()` („2 Lücken, 12 s fehlen (0,2 %): 0:41:12–0:41:19, …“).
   - `shift_chapters`: Kapitelzeiten um die vorher fehlende Zeit verschieben.
2. `rescue::run_rescue(runner, ffmpeg, job, sink, cancel, command)`:
   - Schleife: Teil `n` mit Range `(pos, end)` nach `<ziel>.rNN.part`;
     Fortschritt auf den Gesamttitel umgerechnet.
   - `ReadError` mit erreichter Stelle `r` > 0,5 s → Teil behalten, Lücke ab
     `pos + r`; sonst Teil verwerfen und den Sprung vergrößern.
   - Andere Fehler (voll, Rechte, Abbruch) → Teile löschen, Fehler weitergeben.
   - Ende: ein Teil → umbenennen; mehrere → concat-Liste, `-f concat -safe 0`,
     `-map 0 -c copy`, Kapitel per FFMETADATA mit verschobenen Zeiten.
   - Kein einziges lesbares Teil → `ExportError::ReadError` (Disc unrettbar).
3. Warteschlange: `FfmpegExecutor` nutzt bei `job.rescue` den Rettungsweg für
   `read_item` (Staging) und den verlustfreien Export; die Lücken landen als
   Hinweis am Job und im Protokoll.
4. UI: Hinweise zeigen die Lücken; Chip „Rettungsmodus“ aus Task_32.
5. Doku: `docs/architecture.md`, `docs/testing.md`, `docs/conventions.md`.

## Tests

- `tests/rescue.rs` (reine Logik): Sprungfolge, Bericht/Prozent/Text,
  Kapitelverschiebung.
- `tests/rescue_export.rs` (geskripteter Fake-Runner, der die `.part`-Datei
  anlegt): eine Lücke; mehrere Lücken; Fehler direkt nach dem Sprung →
  Sprung wächst; Lücke bis zum Ende; Titel ganz unlesbar → Fehler; Abbruch
  räumt Teile weg; anderer FFmpeg-Fehler wird weitergegeben; concat-Befehl
  (Listendatei, `-ss` vor `-i`, Reihenfolge der Teile).
- `tests/queue_rescue.rs`: Job mit `rescue` nimmt den Rettungsweg, Lücken als
  Hinweis.

## Manuelles Prüfprotokoll

1. Verkratzte DVD mit „Mit Lücken retten“ → fertige MKV, spielbar, Hinweis mit
   Lücken; Ton bleibt synchron hinter den Nahtstellen.
2. Dasselbe mit einer Blu-ray.
3. Abbrechen mitten im Rettungslauf → keine Rest-Dateien im Archiv.

## Risiken

- Seek-Ungenauigkeit/A-V-Versatz an Nahtstellen (FFmpeg warnt selbst).
- Teile mit unterschiedlichen Streams: concat nimmt die Streams des ersten
  Teils; Spurenauswahl ist für alle Teile gleich.
- Hängendes Laufwerk: Abbruch beendet FFmpeg, das Laufwerk kann trotzdem
  nachlaufen.

## Erkenntnisse für Folge-Agenten

- `export::run_ffmpeg_keep_partial` behält bei einem Lesefehler das bis dahin
  Gelesene (statt es zu löschen); nur der Rettungsweg nutzt das.
- Sprung-Logik: nach einem Teil mit Inhalt immer erst 2 s, danach pro
  Fehlversuch ohne Inhalt 5/15/60/300 s. Ein `Ffmpeg`-Fehler ohne
  Lesefehler-Marker zählt nur als Fehlversuch, wenn schon eine Lücke offen ist
  (Seek in die Fehlstelle); sonst wird er weitergegeben.
- Ein einziges Teil wird nur umbenannt (kein concat); mehrere Teile laufen über
  `ffconcat version 1.0` mit `-safe 0`, `-map 0 -c copy`, Kapitel per
  FFMETADATA (`-map_chapters 1`), sonst `-map_chapters -1`.
- `JobExecutor::read_item`/`encode_item` liefern jetzt Hinweise mit
  (`Vec<String>`); `execute_action` hängt sie an `warnings` und `log`.
- Mit echtem FFmpeg geprüft: Zusammenfügen, Dauer, Spuren, Kapitel
  (`tests/rescue_export.rs::echtes_ffmpeg_fuegt_die_teile_zusammen`). Nicht
  geprüft (manuelles Protokoll offen): Seek-Genauigkeit und A/V-Versatz an
  Nahtstellen mit einer echten verkratzten DVD/Blu-ray.
- Nicht abgedeckt: MakeMKV-Titel (kein Seek-Neustart) und Kodieren direkt aus
  Ordnern/ISOs (Festplattenquellen sind nicht verkratzt). Der Schnell-Export auf
  „Neue Disc“ meldet den Lesefehler, rettet aber nicht.
