# Task_32 – Lesefehler beim Export erkennen (Rettungsmodus, Stufe 1)

## Ziel

Ein Kratzer mitten im Titel darf nie mehr eine stillschweigend abgeschnittene
Datei als „fertig“ hinterlassen. Plattenbau erkennt den Lesefehler, verwirft die
Teildatei, meldet Stelle und Ursache verständlich und bietet an, den Job im
Rettungsmodus (Task_33) zu wiederholen.

## Hintergrund

Recherche 2026-12-02 (FFmpeg-/VideoLAN-Quelltext, nicht an echter Disc geprüft):

- DVD: `dvdvideodec.c` meldet bei unlesbarem Block „Unable to read next block of
  PGC“, libdvdnav „Error reading from DVD.“/„Error reading NAV packet.“. Es gibt
  keine Demuxer-Option zum Überspringen; `-err_detect ignore_err
  -fflags +discardcorrupt` (Task_27) hilft nur bei korrupten, nicht bei
  fehlenden Daten.
- `fftools/ffmpeg_demux.c`: „Error during demuxing“, danach Exit-Code 0, solange
  kein `-xerror` gesetzt ist. `run_ffmpeg_with_progress` hält das für Erfolg.
- Blu-ray: libbluray überspringt defekte 6144-Byte-Units (`_skip_unit`), FFmpegs
  `bluray:`-Protokoll wertet zwei Fehl-Units hintereinander als Dateiende →
  abgeschnittener Titel, ebenfalls Exit 0.
- Ein Kratzer zeigt sich deshalb an Lesefehler-Markern in stderr (Loglevel
  `error` reicht) und an einer Ausgabe, die deutlich vor dem Titelende endet.

## Abhängigkeiten

- Task_14 (`.part`-Dateien), Task_13 (Warteschlange), Task_27 (Fehlertoleranz).

## Umsetzung (TDD)

1. `export::has_read_error(stderr)`: Marker `error during demuxing`,
   `unable to read next block`, `error reading from dvd`, `error reading nav
   packet`, `input/output error`, `i/o error`, `read error` (case-insensitiv).
2. `ExportError::ReadError { reached_secs, total_secs }`, Meldung beginnt mit
   `READ_ERROR_PREFIX` („Lesefehler“) und nennt die Stelle („bei 0:41:12 von
   1:32:00“) und den Rettungsmodus.
3. `run_ffmpeg_with_progress`: letzte `out_secs` mitschreiben. Lesefehler-Marker
   (bei Exit 0 und bei Exit ≠ 0) → `.part` löschen, `ReadError`. Ohne Marker
   bleibt alles wie bisher (kein Prozent-Schwellwert: Playlist-/IFO-Laufzeiten
   sind zu ungenau für Fehlalarme).
4. Warteschlange: `Job.rescuable` (serde default) wird gesetzt, wenn der Fehler
   mit `READ_ERROR_PREFIX` beginnt; `Job.rescue` (serde default) schaltet den
   Rettungsmodus ein. `Queue::retry_rescue(id)` setzt `rescue = true` und
   wiederholt. Tauri-Command `queue_retry_rescue`.
5. UI `QueueView.svelte`: bei `rescuable` zusätzlicher Knopf „Mit Lücken retten“
   (Prop `onRescue`, optional), Chip „Rettungsmodus“ bei `rescue`.

## Tests

- `tests/export_read_error.rs`: Marker-Erkennung; Fake-Runner mit Exit 0 +
  Marker → `ReadError` mit erreichter Stelle, keine Zieldatei, keine `.part`;
  Exit ≠ 0 + Marker ebenso; Exit 0 ohne Marker → Erfolg wie bisher;
  Meldungstext.
- `tests/queue_rescue.rs`: `rescuable` nach Lesefehler, nicht nach anderem
  Fehler; `retry_rescue` setzt Flag und Status; alte Queue-JSON ohne die Felder
  lädt.
- `tests/ui/QueueRescue.test.ts`: Knopf nur bei `rescuable`, Klick ruft
  `onRescue`, Chip bei `rescue`.

## Manuelles Prüfprotokoll

1. Verkratzte DVD verlustfrei exportieren → Job „Fehler“ mit Stelle, kein
   abgeschnittenes MKV im Archiv, Knopf „Mit Lücken retten“.
2. Unbeschädigte Disc → unverändert fertig, kein Hinweis.

## Erkenntnisse für Folge-Agenten

- Erkannt wird ausschließlich über stderr-Marker (`export::has_read_error`),
  nicht über „Ausgabe kürzer als Titel“: IFO-/Playlist-Laufzeiten sind zu
  ungenau. Die Prüfung steht vor `out.success()`, weil FFmpeg nach einem
  Demux-Fehler mit 0 endet.
- Die erreichte Stelle kommt aus dem letzten `-progress`-Block (`out_time_us`);
  bei `range` ist sie relativ zum Range-Start.
- Die Warteschlange erkennt den Lesefehler am Text (`READ_ERROR_PREFIX`), weil
  `JobExecutor` Fehler als `String` liefert.
- `QueueView` hat `onRescue` als optionale Prop; alte Tests bleiben gültig.
- Analyse (`probe_title`) wurde bewusst nicht geändert: Lesefehler beim Proben
  bleiben „unlesbar“, ffprobe liest nur den Anfang.
- Ungeprüft (manuelles Protokoll offen): Exit-0-Verhalten mit echter verkratzter
  Disc.
