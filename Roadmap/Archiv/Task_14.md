# Task_14: Archiv-Sicherheit

> ## ⚠️ PFLICHT – BEVOR DU IRGENDETWAS ANDERES TUST
>
> 1. **Lies als Allererstes die Datei `AGENTS.md` im übergeordneten Ordner `Roadmap/`** (von hier: `../AGENTS.md`) und befolge sie strikt.
> 2. **Deine allererste Aktion** ist, diese Datei in `RUN_Task_14.md` umzubenennen, um den Task als laufend zu markieren. Das passiert **noch bevor irgendein Code geschrieben** wird.

## Ziel

Das Archiv bleibt verlässlich: Vor jedem Job wird geprüft, ob genug Speicherplatz frei ist; Dateien werden zuerst als Temp-Datei geschrieben und erst nach Erfolg umbenannt; für jede Datei wird eine Prüfsumme in einem Manifest festgehalten; bereits archivierte Episoden/Filme werden erkannt; jeder Job schreibt ein Protokoll.

## Kontext & Abhängigkeiten

- **Voraussetzung:** Task_13 archiviert.
- **Relevantes Vorwissen:** Warteschlange (Task_13), Pfade (Task_09), Export/Encode (Task_03/12).

## Umfang

**Gehört dazu:**

- Speicherplatzprüfung (Zielfestplatte und Arbeitsordner) anhand Remux-Größe bzw. Größenschätzung + Sicherheitsreserve; verständliche Meldung, Job wartet.
- Schreiben nach `<name>.part` und atomares Umbenennen nach Erfolg; Aufräumen verwaister `.part`-Dateien beim Start.
- Prüfsummen (z. B. BLAKE3 oder xxHash3, schnell bei großen Dateien) in einem Manifest pro Serie/Film (`.plattenbau/manifest.json`) mit Quelle, Profil, Datum.
- Archiv-Index: Erkennung bereits vorhandener Episoden/Filme (über Manifest/NFO-IDs) → Hinweis in der Zuordnungstabelle ("schon archiviert").
- Funktion "Archiv prüfen": Prüfsummen erneut berechnen und Abweichungen melden.
- Job-Protokoll (Text) mit FFmpeg-Befehl, Dauer, Warnungen; in der GUI einsehbar.

**Gehört nicht dazu:**

- Backups auf mehrere Platten, Cloud-Sync.

## Umsetzungsschritte

1. [ ] Speicherplatzabfrage (Windows `GetDiskFreeSpaceExW`) hinter Trait kapseln und testen.
2. [ ] Temp-Datei + Umbenennen in den Export-Pfad integrieren.
3. [ ] Prüfsummen-Berechnung (gestreamt) und Manifest implementieren.
4. [ ] Archiv-Index und Duplikaterkennung implementieren; in Task_08-Zuordnung als Hinweis einbinden (Startepisode nachfolgender Discs ableiten, siehe offene Frage in Task_08).
5. [ ] "Archiv prüfen" implementieren.
6. [ ] Job-Protokolle schreiben und in der GUI anzeigen.

## Tests

Alle Tests dieses Tasks werden permanent in `tests/` im Hauptverzeichnis des Projekts abgelegt (siehe `AGENTS.md`).

- Zu wenig Platz (gemockt) → Job startet nicht, Meldung erscheint.
- Abbruch mitten im Schreiben → keine fertige Zieldatei, nur `.part`, das beim Start aufgeräumt wird.
- Manifest enthält korrekte Prüfsumme; Manipulation einer Datei wird von "Archiv prüfen" erkannt.
- Duplikat: bereits archivierte Episode wird in der Zuordnung markiert.

## Akzeptanzkriterien

Der Task gilt erst als fertig, wenn alle Punkte erfüllt und durch Tests oder einen konkreten Befehl belegt sind:

- [ ] Kein Szenario hinterlässt eine halb geschriebene Datei unter dem endgültigen Namen (Tests).
- [ ] "Archiv prüfen" meldet eine absichtlich veränderte Datei (Test).
- [ ] Alle Tests grün.

## Offene Fragen / Annahmen

- **Stand nach Task_13:** Schreiben passiert in `export::run_ffmpeg_with_progress` (Remux, Encode, Staging); Job-Ende in `queue::FfmpegExecutor::finish` – dort Manifest/Prüfsummen ergänzen. Speicherplatzprüfung vor dem Job-Start im Tauri-Scheduler (`queue_cmds::spawn_action`) oder in `queue_add`.
- **Stand nach Task_03:** Das Löschen unvollständiger Dateien passiert bereits in `export::run_ffmpeg_with_progress`; hier auf `.part` + Umbenennen umstellen.
- Algorithmus der Prüfsumme (BLAKE3 vs. xxHash3) wird hier entschieden und in README notiert.

## Notizen zu diesem Task

- Prüfprotokoll: `tests/archive.rs` (Platzprüfung mit Fake und echter Windows-API, `.part`-Verhalten bei Erfolg/Abbruch mit echtem FFmpeg, Aufräumen, Manifest/BLAKE3, Verifikation „geändert/fehlt“, Archiv-Index → Startepisode) und `tests/queue_run.rs::finished_jobs_write_a_checksum_manifest_and_a_log`. Die GUI-Schaltfläche „Archiv prüfen“ kommt mit der Einstellungsseite (Task_15); Command `verify_archive(root)` existiert.

## Abschluss-Checkliste

Reihenfolge und Details stehen in `AGENTS.md`, Abschnitt "Abschluss- und Archivierungs-Workflow".

- [x] Alle Akzeptanzkriterien erfüllt, Tests liegen permanent in `tests/` und laufen grün
- [x] Abschnitt "Erkenntnisse für Folge-Agenten" unten ausgefüllt
- [x] Folge-Tasks und `Roadmap/README.md` geprüft und bei Bedarf angepasst
- [x] Datei ohne `RUN_` nach `Roadmap/Archiv/` verschoben

## Erkenntnisse für Folge-Agenten

- **Umgesetzt (und Abweichungen vom Plan):** `plattenbau_core::archive`: `DiskSpace`-Trait + `SystemDiskSpace` (`GetDiskFreeSpaceExW`, nimmt den nächsten existierenden Elternordner), `check_space` (+1 GB Reserve, deutsche Meldung), `part_path` (`x.mkv.part`), `cleanup_parts` (rekursiv), `media_dir_for` (Serien-/Filmordner), Manifest `<Medienordner>/.plattenbau/manifest.json` mit `ManifestEntry{file (relativ, /), size, blake3, season, episodes, source, profile, created}`, `add_to_manifest`, `verify_archive` → `VerifyIssue::{Missing, Changed}`, `archived_episodes` + `next_unarchived_episode`. **BLAKE3** gewählt (schnell, Crate `blake3`). `export::run_ffmpeg_with_progress` schreibt jetzt immer nach `.part` und benennt nach Erfolg um (betrifft Remux, Encode, Staging). `queue::Job.log` (Protokoll, serde-default) wird in `execute_action` geführt; `FfmpegExecutor::finish` schreibt das Manifest. Tauri: Platzprüfung in `queue_add` und vor jedem Encode-Start (`queue_cmds::spawn_action` → Job „Fehler“ mit Meldung), Aufräumen von `.part` im Ziel- und Arbeitsordner beim Start und bei `queue_add`, `propose_plan` schlägt die Startepisode aus dem Archiv-Index vor (`target_dir` + `media`), Command `verify_archive(root)`, `naming::media_folder`. GUI: „Protokoll“ je Job in der Warteschlange.
- **Learnings & Stolpersteine:** Unter Windows schlägt `rename` fehl, wenn das Ziel existiert → bei „Überschreiben“ vorher löschen. Mehrzeilige Rust-Muster in Python-Edit-Skripten: echte Zeilenumbrüche nur in `\"\"\"`-Strings, sonst `\n`.
- **Wichtige Entscheidungen und ihre Gründe:** Manifest pro Serie/Film statt global → Archiv bleibt verschiebbar. Duplikate werden über Zielpfad (`preview_targets` „existiert bereits“) und Archiv-Index (Startepisode) erkannt.
- **Auswirkungen auf Folge-Tasks:** Task_15: Einstellungsseite mit „Archiv prüfen“ (`verifyArchive(targetDir)`), Arbeitsordner, Parallelität. Task_16: nichts Neues.
- **Hinweise zu Tests und Befehlen:** `tests/archive.rs`, `tests/queue_run.rs`, `tests/ui/QueueView.test.ts`.
