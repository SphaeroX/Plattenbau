# Task_13: Warteschlange

> ## ⚠️ PFLICHT – BEVOR DU IRGENDETWAS ANDERES TUST
>
> 1. **Lies als Allererstes die Datei `AGENTS.md` im übergeordneten Ordner `Roadmap/`** (von hier: `../AGENTS.md`) und befolge sie strikt.
> 2. **Deine allererste Aktion** ist, diese Datei in `RUN_Task_13.md` umzubenennen, um den Task als laufend zu markieren. Das passiert **noch bevor irgendein Code geschrieben** wird.

## Ziel

Mehrere Discs/Quellen können nacheinander in eine Warteschlange gestellt werden: Während ein Job kodiert, kann der Nutzer die nächste Disc einlesen, zuordnen und hinzufügen. Die GUI zeigt Status pro Job und gesamt; die Warteschlange übersteht einen Programmneustart und kann pausiert und fortgesetzt werden.

## Kontext & Abhängigkeiten

- **Voraussetzung:** Task_09 und Task_12 archiviert.
- **Relevantes Vorwissen:** Export-/Encode-Jobs (Task_03/12), Zuordnungsplan und Pfade (Task_08/09), NFO/Artwork (Task_10), Laufwerke (Task_04).

## Umfang

**Gehört dazu:**

- Job-Modell: Quelle, Zuordnungsplan, Profil, Spurenauswahl, Status (wartend, Einlesen, Kodieren, fertig, Fehler, abgebrochen), Fortschritt.
- Zweistufiger Ablauf je Job, wo nötig: Disc-Quelle zuerst verlustfrei in einen Arbeitsordner einlesen (damit die Disc schnell frei wird), dann aus dem Arbeitsordner kodieren; Ordnerquellen direkt.
- Scheduler: Einlesen (Laufwerk) und Kodieren laufen getrennt; konfigurierbare Anzahl paralleler Encodes (Standard 1).
- Persistenz (z. B. SQLite im App-Datenordner); beim Start werden unterbrochene Jobs erkannt und fortgesetzt bzw. neu gestartet.
- GUI: Warteschlangenansicht mit Reihenfolge ändern, Pausieren, Abbrechen, Entfernen, Gesamtfortschritt und Restzeit.

**Gehört nicht dazu:**

- Benachrichtigung und automatisches Auswerfen (Task_15), Prüfsummen/Temp-Dateien (Task_14).

## Umsetzungsschritte

1. [ ] Job-Modell und Zustandsautomat testgetrieben implementieren (erlaubte Übergänge).
2. [ ] Persistenz implementieren.
3. [ ] Scheduler mit getrennten Einlese- und Kodier-Slots implementieren.
4. [ ] Arbeitsordner-Logik (Ort konfigurierbar, Aufräumen nach Erfolg) implementieren.
5. [ ] Wiederaufnahme nach Neustart implementieren.
6. [ ] Warteschlangen-GUI bauen.
7. [ ] End-to-End-Test mit zwei Fixture-Quellen.

## Tests

Alle Tests dieses Tasks werden permanent in `tests/` im Hauptverzeichnis des Projekts abgelegt (siehe `AGENTS.md`).

- Zustandsautomat: ungültige Übergänge werden abgelehnt.
- Scheduler: Einlesen von Job 2 läuft parallel zu Kodieren von Job 1; maximal N Encodes gleichzeitig (mit gemockten Prozessen).
- Persistenz: nach simuliertem Neustart sind Jobs und Status wiederhergestellt; laufender Job wird erneut gestartet.
- Integrationstest: zwei Fixture-Quellen werden nacheinander vollständig archiviert.
- Vitest: Warteschlangenansicht zeigt Status, Pausieren sendet Command.

## Akzeptanzkriterien

Der Task gilt erst als fertig, wenn alle Punkte erfüllt und durch Tests oder einen konkreten Befehl belegt sind:

- [ ] Zwei Jobs laufen ohne Nutzereingriff durch; Ergebnisdateien liegen am Zielpfad (Integrationstest).
- [ ] Nach Beenden und Neustart der App erscheint die Warteschlange unverändert (Test).
- [ ] Alle Tests grün.

## Offene Fragen / Annahmen

- Ort und Größe des Arbeitsordners: Standard auf der internen Festplatte (schneller), änderbar – Annahme.

## Notizen zu diesem Task

- **E2E-Prüfprotokoll (2026-11-27, echte App):** Ordner-Quelle → Zuordnung (Live-TVmaze, S01E01 Rose) → „Ausgabe“ (H.265·MKV·Hoch, Encoder „NVIDIA (NVENC)“, ca. 37 MB, Spuren de Standard + en) → „In Warteschlange“ → Seite Warteschlange, Job „Doctor Who (2005) · Staffel 1 · Disc 1“ läuft bis „Fertig“ (100 %). Ergebnis: HEVC per `hevc_nvenc`, Ton de/en, NFO, Poster, Thumb. App beendet und neu gestartet → Warteschlange aus `%APPDATA%/de.plattenbau.app/queue.json` wieder da („1 Jobs · 1 fertig“). Kleinigkeit behoben: ohne laufenden Job stand „Restzeit wird berechnet …“ → jetzt „nichts in Arbeit“ (UI-Test).
- Paralleles Einlesen einer zweiten Disc während des Kodierens ist per Scheduler-Test belegt; mit echter Hardware nicht prüfbar (kein Laufwerk).

## Abschluss-Checkliste

Reihenfolge und Details stehen in `AGENTS.md`, Abschnitt "Abschluss- und Archivierungs-Workflow".

- [x] Alle Akzeptanzkriterien erfüllt, Tests liegen permanent in `tests/` und laufen grün
- [x] Abschnitt "Erkenntnisse für Folge-Agenten" unten ausgefüllt
- [x] Folge-Tasks und `Roadmap/README.md` geprüft und bei Bedarf angepasst
- [x] Datei ohne `RUN_` nach `Roadmap/Archiv/` verschoben

## Erkenntnisse für Folge-Agenten

- **Umgesetzt (und Abweichungen vom Plan):** `plattenbau_core::queue`: `JobStatus` (waiting/reading/staged/encoding/done/failed/cancelled), `transition(status, Event)` (Zustandsautomat), `Job{items: Vec<JobItem{title, range, output, episode}>, profile, metadata, read_next, encode_next, staged, item_percent, eta_secs, error, warnings}`, `Job::needs_staging()` (Laufwerk + Profil), `schedule(queue, max_encodes)` (ein Laufwerksleser, N Encoder; verlustfreie Laufwerksjobs belegen das Laufwerk), `Queue::{move_job, remove, retry, overall_percent}`, `QueueStore` (**JSON statt SQLite** – reicht für wenige Jobs, atomar geschrieben; Laden setzt unterbrochene Jobs zurück), Trait `JobExecutor` + `FfmpegExecutor` (Staging mit `export::run_stage` = `-map 0 -c copy`, damit Stream-Indizes für die Spurenauswahl gültig bleiben; danach Encode/Remux; `finish` schreibt NFO/Artwork und löscht den Arbeitsordner), `execute_action` (gemeinsam für Tauri und Tests), `run_until_idle`. `OutputProfile: Default`. Settings: `work_dir`, `parallel_encodes` (1). Tauri: `src-tauri/src/queue_cmds.rs` (statische Queue, Scheduler-Thread alle 400 ms, Event `queue-changed`, Speichern bei Änderungen) + `queue_add` in `lib.rs`. GUI: Seite „Warteschlange“ (`QueueView`, Pausieren/Abbrechen/Entfernen/Reihenfolge/Erneut, „+ Nächste Disc“ → `resetSource()`); „Ausgabe“ fügt jetzt zur Warteschlange hinzu statt direkt zu exportieren (`export_plan` bleibt als Command bestehen, wird von der GUI nicht mehr genutzt).
- **Learnings & Stolpersteine:** Der Tick markiert Jobs sofort als laufend (sonst Doppelstart im nächsten Tick); der Arbeits-Thread setzt die Markierung zurück, bevor `execute_action` den echten Übergang macht. Debug-Build startet ohne Vite (Port 1420) nur eine Fehlerseite – für Neustart-Tests `npm run dev` separat starten. Clippy: `Queue { jobs, ..Default::default() }` statt Feldzuweisung nach `default()`.
- **Wichtige Entscheidungen und ihre Gründe:** Verlustfreie Disc-Jobs lesen direkt ins Archiv (kein Staging). Pausieren verhindert nur neue Schritte; laufende Dateien werden fertig.
- **Auswirkungen auf Folge-Tasks:** Task_14: `.part`-Schreiben + Umbenennen in `run_ffmpeg_with_progress`, Speicherplatzprüfung vor `queue_add`/Job-Start, Manifest in `FfmpegExecutor::finish`. Task_15: Auto-Auswerfen nach Ende der Lesephase (`Action::StartRead` fertig) und Benachrichtigung bei Job-Ende im Tauri-Thread; `parallel_encodes`/`work_dir` in der Einstellungsseite.
- **Hinweise zu Tests und Befehlen:** `tests/queue_model.rs`, `tests/queue_run.rs` (echtes FFmpeg, `Box::leak` für die `'static`-Queue), UI `tests/ui/QueueView.test.ts`.
