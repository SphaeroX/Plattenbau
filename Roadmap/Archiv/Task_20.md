# Task_20 – Hänger beim Einlesen & Protokolldatei

## Ziel

Ein Tester meldete: Ein Job („Two and a Half Men · Staffel 1 · Disc 1“, H.265/MKV) kam nicht
voran, die Restzeit stieg von 26 auf über 31 Stunden, unter „Protokoll“ stand nichts
Brauchbares, und das Ergebnis vom Vortag war nicht mehr da. Nach Disc raus/rein und neuem
Start lief es normal, das Laufwerk war dabei deutlich leiser.

Aufgabe: Ursachen im Code suchen und beheben; in jedem Fall eine Protokolldatei schreiben,
aus der sich später ablesen lässt, woran ein Job gescheitert ist oder hängt.

## Befund

Eine steigende Restzeit heißt: FFmpeg läuft und meldet weiter Fortschritt, die Ausgabe-
Position bewegt sich aber kaum (die Restzeit rechnet mit der Durchschnittsgeschwindigkeit).
Die genaue Ursache des gemeldeten Falls lässt sich ohne Protokoll nicht belegen. Gefunden
wurden diese Fehler, die genau dieses Bild erzeugen können:

1. **FFmpeg überlebte die App.** Nach dem Schließen des Fensters lief ein gestarteter
   FFmpeg unsichtbar weiter und las weiter von der Disc. Beim nächsten Start nahm die
   Warteschlange denselben Job wieder auf – zwei Leser auf einer Disc, das Laufwerk
   springt hin und her und beide kommen fast nicht voran. Passt zum lauten Laufwerk und
   dazu, dass es nach dem Auswerfen (der alte FFmpeg bricht dann ab) normal lief.
2. **Schnell-Export und Analyse liefen parallel zur Warteschlange** auf derselben Disc
   (im Zielordner des Testers lag eine Datei des Schnell-Exports, `…_title01.mkv`).
3. **Abbrechen + Erneut:** Der auslaufende alte Lauf setzte den neu gestarteten Job
   wieder auf „Abgebrochen“ und entfernte dessen Abbruch-Token; ein weiteres „Erneut“
   startete dann einen zweiten FFmpeg neben dem ersten.
4. **Freigeben vor dem Start:** Die Tauri-Schicht nahm ihre Reservierung kurz zurück,
   bevor `execute_action` den Job übernahm – in diesem Fenster konnte der Planer
   denselben Job ein zweites Mal starten.
5. **Die App ließ sich doppelt starten.** Beide Instanzen luden dieselbe `queue.json`
   und starteten dieselben Jobs – wieder zwei FFmpeg auf einer Disc und derselben Datei.
6. **Kein Ende bei Stillstand:** Ein hängender FFmpeg blockierte die Warteschlange
   unbegrenzt.
7. **stdout-Leser brach bei ungültigem UTF-8 ab**; danach läuft die Pipe voll und der
   Kindprozess blockiert für immer.
8. Ein Panic bei gehaltenem Queue-Lock fror alle weiteren Jobs und die Anzeige ein.

„Das Ergebnis vom Vortag ist weg“ erklärt sich dadurch, dass ein nie fertig gewordener
Job nur `.part`-Dateien bzw. Zwischendateien im Arbeitsordner hinterlässt, die beim
nächsten Start bewusst aufgeräumt werden.

## Umsetzung (TDD)

- `process`: Zeilen verlustfrei lesen (`for_each_line_lossy`), stderr schon während des
  Laufs liefern (`spawn_logged`) und nur das Ende im Speicher halten, Kindprozesse an ein
  Job-Objekt hängen (`windows-sys`-Features `Win32_System_JobObjects`,
  `Win32_System_Threading`; für die Ortszeit im Protokoll `Win32_System_SystemInformation`
  – keine neue Abhängigkeit).
- `applog`: `FileLog`, `LoggingRunner`.
- `export`: Wächter `Patience` (15 min, plus Startposition als Schonfrist vor der ersten
  Ausgabe), `ExportError::Stalled`.
- `queue`: `claim`, Besitzprüfung in `execute_action`, `LoggingExecutor`,
  `save_if_changed` (vorher wurde `queue.json` bei laufendem Job alle 400 ms neu
  geschrieben), `reads_from`/`uses_source`, Arbeitsordner entfernter Jobs löschen,
  unlesbare `queue.json` als `queue.broken.json` sichern, Platzschätzung für Teilbereiche
  (`remaining_output_mb`, vorher zählte jede Episode eines Sammeltitels als ganzer Titel)
  und für den Arbeitsordner (`remaining_staging_mb`, vorher ungeprüft).
- Neue Abhängigkeit `tauri-plugin-single-instance` (offizielles Tauri-Plugin, MIT/Apache-2.0):
  verhindert die zweite Instanz und holt stattdessen das laufende Fenster nach vorn. Eine
  eigene Sperrdatei hätte dafür zusätzlich eine native Meldung und Fensteransteuerung
  gebraucht.
- Tauri/GUI: Protokolldatei, Karte „Protokolldatei“ in der Warteschlange, Sperre gegen
  zwei Leser, Hinweistext zur Entschlüsselung auf „Neue Disc“ korrigiert.

## Tests

`tests/process_stream.rs`, `tests/applog.rs`, `tests/export_stall.rs`,
`tests/queue_safety.rs`, `tests/app_wiring.rs`, `tests/ui/LogInfo.test.ts`; Unit-Test für das Job-Objekt in
`core/src/process.rs` (nur Windows).

## Prüfprotokoll

Unter Linux (Debug-Build, virtueller Bildschirm, System-FFmpeg 6.1) am 2026-12-01 geprüft:
App mit vorbereiteter `queue.json` gestartet (ein verlustfreier Ordner-Job, ein „Disc“-Job
mit H.264 über den Arbeitsordner, zwei Teilbereiche) → beide Jobs „Fertig“, Dateien und
Manifest geschrieben, Arbeitsordner leer, `plattenbau.log` vollständig; ein zweiter Start
beendet sich nach 0,2 s. Oberfläche (Karte „Protokolldatei“, Stillstands-Meldung) im
Browser mit simuliertem Backend angesehen.

Offen, nur unter Windows mit echter DVD prüfbar:

1. Job starten, App während „Einlesen“ schließen → im Task-Manager läuft kein
   `ffmpeg.exe` mehr.
2. App neu starten → Job setzt fort, das Laufwerk liest ruhig.
3. Während „Einlesen“ auf „Neue Disc“ dieselbe Disc analysieren bzw. „Verlustfrei
   exportieren“ → verständliche Ablehnung.
4. `plattenbau.log` enthält Start, Befehlszeile, Fortschritt pro Minute und Ergebnis.

## Erkenntnisse für Folge-Agenten

- Restzeit steigt = FFmpeg lebt, Position steht. Erst in `plattenbau.log` die Zeilen
  `progress: … (no progress for N s)` und `stderr:` ansehen.
- Unter Linux baut auch die Tauri-App (`libwebkit2gtk-4.1-dev`, `libgtk-3-dev`,
  Platzhalter in `src-tauri/binaries/`); Windows-Code im Core lässt sich mit
  `cargo clippy --target x86_64-pc-windows-msvc` nur in einem Hilfsprojekt prüfen, das
  die Datei per `#[path]` einbindet (ring/blake3 brauchen sonst MSVC).
- `Command::output()` hängt Kinder nicht ans Job-Objekt; deshalb `spawn` +
  `wait_with_output` in `SystemRunner::run`.
- `FfmpegExecutor` und die öffentlichen `run_*`-Funktionen behalten ihre Signaturen
  (bestehende Tests); Protokollierung kommt über Dekorierer dazu.
