# Task_48 – MakeMKV-Backend: vollständiges Disc-Backup (`backup --decrypt`)

## Ziel

Mit installiertem MakeMKV kann Plattenbau zusätzlich zum Titel-Export ein
vollständiges, entschlüsseltes Disc-Backup (BDMV- bzw. VIDEO_TS-Struktur mit
Menüs, Extras und – bei 3D – dem MVC-Track) in einen Zielordner schreiben.
Das ist der Ausweg für alles, was der Titel-Weg nicht abbildet (BD-J-Menüs,
3D-Track, Bonusstruktur, BDAV → Task_49). Ohne MakeMKV bleibt es beim
bisherigen Verhalten mit klarer Meldung.

## Hintergrund

- Heute: `core/src/bluray/makemkv.rs` kennt `info_command` (`--robot <MESSAGES> info disc:N`),
  `mkv_command` (`--robot <MESSAGES> mkv disc:N <titel> <ordner>`),
  `parse_robot` (MSG/CINFO/TINFO/SINFO/PRGV), `rip_progress` und
  `license_state`; `bluray_backend` (`auto`/`libbluray`/`makemkv`).
  `docs/bluray.md` hält fest: „ein zusätzliches `backup --decrypt` gibt es
  noch nicht“. ISO öffnet MakeMKV nicht (dort bleibt es bei libbluray).
- MakeMKV-Kommandozeile (aus `makemkvcon f --help`/MakeMKV-Doku/Forum):
  `makemkvcon backup [--decrypt] disc:<n> <zielordner>`. `backup` sichert die
  komplette Disc-Struktur; `--decrypt` entschlüsselt dabei (ohne Decrypt bleibt
  die Kopie verschlüsselt und ist für libbluray/Player nur mit Key nutzbar —
  hier immer `--decrypt`). Fortschritt kommt wie beim Rip über
  `PRGC`/`PRGT`/`PRGV:current,overall,max`; Meldungen über `MSG:<code>,<flags>,<text>`;
  Fehler über Exit-Code ≠ 0, letzte `MSG`-Zeile ist die beste Meldung
  (makemkvcon schreibt im Robot-Modus nichts auf stderr).
- Zielstruktur: MakeMKV legt im Zielordner `BDMV/` (bzw. `VIDEO_TS/` bei DVD)
  und `CERTIFICATE/` an. Der Ordner muss existieren oder von uns angelegt
  werden; ein vorhandener nichtleerer Zielordner darf nicht überschrieben
  werden (Archivregel).
- Größen: ein volles BD-Backup ist so groß wie die Disc (25–100 GB). Die
  Schätzung kann aus den `TINFO`-Größen (Summe) kommen; wenn keine vorliegen,
  `archive::check_space` mit konservativem Faktor (z. B. 1,1 × Summe oder
  2,2 × Hauptfilm).
- 3D (Task_47): `backup` mit `--decrypt` erhält beide Views (MakeMKV schreibt
  die vollständige Struktur inkl. SSIF/MVC). Das ist der dokumentierte Weg für
  den 3D-Erhalt, solange FFmpeg kein MVC kann.

## Abhängigkeiten

- Task_29 (MakeMKV-Backend), vorhanden.
- Task_47 (3D-Erkennung) für Hinweise, nicht technisch nötig.
- Task_49 (BDAV/AVCHD) kann auf das Backup als Ausweg verweisen.

## Umsetzung (TDD)

1. `core/src/bluray/makemkv.rs`:
   - `pub fn backup_command(exe: &Path, disc: u32, dest_dir: &Path) -> CommandSpec`:
     `--robot`, `MESSAGES`, `backup`, `--decrypt`, `disc:<n>`, `dest_dir`
     (Reihenfolge wie bei `mkv_command`; die Optionen nach dem Subkommando).
   - `pub fn backup_progress(line: &str) -> Option<f64>` — kann `rip_progress`
     mitbenutzen (PRGV-Format identisch); ein Test belegt beides.
   - `pub fn backup_summary(events: &[RobotEvent]) -> Option<u64>`: Summe der
     Titelgrößen aus `TINFO`-Größenfeldern, falls vorhanden (für die
     Speicherplatzprüfung). Kein Fehler, wenn leer.
   - `pub fn backup(...)` analog zu `info(...)`: Prozess starten, Zeilen über
     `ProcessRunner::spawn` (mit `CancelToken`) auswerten, Fortschritt über
     Callback, bei Abbruch Prozess beenden und den **neu angelegten** Zielordner
     bzw. unvollständige Ausgabe entfernen (nur was diese Aufgabe geschrieben
     hat; vorhandene Ordner nie löschen).
   - `pub fn looks_like_backup(dir: &Path) -> bool`: `BDMV/index.bdmv` oder
     `VIDEO_TS/VIDEO_TS.IFO` vorhanden — Abschlussprüfung nach Exit-Code 0
     (MakeMKV kann mit 0 enden, ohne alles geschrieben zu haben).
2. Queue/Ablauf (`core/src/queue.rs`, `src-tauri/`):
   - Neues Job-Feld `pub backup: bool` (`#[serde(default)]`), damit alte
     Warteschlangen weiter laden. Bei `backup` gelten: nur mit MakeMKV-Backend
     (`backend == auto|makemkv` und `makemkv_exe` gefunden) und nur für
     Laufwerk-/Ordner-Quellen (kein ISO); der Backend-Zwang `libbluray` lehnt
     mit verständlichem Fehler ab. Kein Titel-Encoding, kein Staging; Ziel ist
     ein Ordner unter dem Archivziel (`<Serien-/Filmerordner>/.plattenbau-backup`
     oder vom Nutzer gewählter Pfad — die genaue Ablage muss zur bestehenden
     Arbeitsordner-/Manifest-Logik passen; Manifest-Eintrag mit Art „backup“).
   - Speicherplatz: `archive::check_space` mit `backup_summary`-Schätzung
     (Fallback 2,2 × Haupttitel) **vor** dem Start; zu wenig Platz → klare
     Zahl, Job bleibt rot mit Meldung.
   - Fortschritt/Abbrechen wie beim Rip über bestehende Events; „Erneut“ räumt
     ein unvollständiges Backup weg (nur wenn es als Backup-Manifest bekannt
     ist) und startet neu.
3. UI: Im Ausgabe-Schritt eine Option „Vollständiges Disc-Backup (nur mit
   MakeMKV)“ mit Kurzerklärung (Menüs/Extras/3D; groß, nicht in Jellyfin
   sichtbar). Sichtbarkeit hängt an `bluray_backend`/MakeMKV-Erkennung.
   `src/lib/api.ts`/`types.ts`, UI-Test.
4. Doku: `docs/bluray.md` (MakeMKV-Abschnitt: `backup --decrypt`, Grenzen
   ISO, 3D), `docs/architecture.md` (Queue-Feld/Manifest-Art),
   `Roadmap/README.md`-Auffälligkeiten.

## Tests

- `tests/bluray_makemkv.rs` (bzw. vorhandene Makemkv-Tests erweitern):
  - `backup_command`-Argumente exakt (`--robot <MESSAGES> backup --decrypt disc:1 <ordner>`).
  - Robot-Fortschritt (`PRGV:…` → 0..1, 0..0 bleibt None) mit Backup-Ausgabe;
    `MSG`-Fehlertexte werden übernommen; Exit 0 ohne `BDMV/index.bdmv` →
    Fehler „unvollständig“.
  - `backup_summary` summiert TINFO-Größen, leer → None.
- `tests/queue.rs`-Muster: Job mit `backup: true` (serde roundtrip mit altem
  JSON ohne Feld → false); Queue lehnt `backup` bei `libbluray`-Zwangsbackend
  und bei ISO mit klarer Meldung ab; Ausführungszweig ruft Backup statt
  Encode (Fake-Runner), Erfolg setzt Status wie vorhandene Jobs; Abbruch
  entfernt nur den eigenen Zielordner (Test mit vorher angelegtem Ordner mit
  Datei → bleibt).
- `tests/archive.rs`: Manifest-Eintrag für Backup unterscheidet sich von
  Titel-Jobs und blockiert keine normalen Exporte.

## Manuelles Prüfprotokoll

1. Blu-ray mit MakeMKV: Backup eines Titels → Zielordner enthält BDMV,
   CERTIFICATE, `index.bdmv`; Abspielen im Player/ffplay über `bluray:` ohne
   Key (entschlüsselt).
2. Abbruch mittendrin: Zielordner weg, keine Reste; Archiv unverändert.
3. Zu wenig Platz: Abbruch vor dem Schreiben mit Zahl.
4. 3D-Disc: Backup enthält SSIF und beide Views (MakeMKV-Log / `ffprobe` auf
   Basis-M2TS).
5. Ohne MakeMKV oder mit `libbluray`-Zwangsbackend: Option ausgegraut bzw.
   klare Fehlermeldung.

## Risiken und Alternativen

- `backup` ist langsam und riesig; nur bewusst als Backup, nie Standard.
- Menü-Wiedergabe bleibt Sache eines Players; Plattenbau spielt nichts ab.
- ISO kann MakeMKV nicht öffnen → dort bleibt es beim bisherigen Weg; ein
  ISO-Backup wäre ein eigenes Vorhaben (UDF-Schreiber).
- Alternative `makemkvcon backup` ohne `--decrypt` (verschlüsselte Kopie für
  Passkey-Nutzer) wird bewusst nicht angeboten.

## Quellen

- MakeMKV-Doku/`makemkvcon`-Hilfe (`backup`, `--decrypt`, `--robot`,
  `MSG`/`PRGV`-Formate): https://www.makemkv.com/ ,
  https://forum.makemkv.com/forum/viewtopic.php?t=26750
- MakeMKV-Forum zu 3D-Tracks und Backup: https://www.makemkv.com/faq/
- Bestehender Code: `core/src/bluray/makemkv.rs`, `docs/bluray.md`
  („6a. Optionales MakeMKV-Backend“)


## Erkenntnisse für Folge-Agenten

- Core: `makemkv::backup_command(exe, disc, dest_dir)` (Argumente wie `mkv_command`, aber `backup --decrypt disc:<n> <ordner>`), `backup_progress` = `rip_progress`, `backup_summary` (Summe TINFO-Code 10, `None` wenn leer), `looks_like_backup` (`BDMV/index.bdmv` oder `VIDEO_TS/VIDEO_TS.IFO`), `backup(runner, m, disc, dest_dir, on_progress)` mit `MakemkvError::{Cancelled, Incomplete, Failed}`. Nichtleerer Zielordner wird abgelehnt; aufgeräumt wird nur, was der Lauf selbst angelegt hat (bzw. der Inhalt eines vorher leeren Ordners).
- Queue: `Job.backup` (serde default), `queue::check_backup_job` und `queue::check_backup_space` sind public (Tauri nutzt sie), Ziel `<Serien-/Filmordner>/.plattenbau-backup`, Manifest `ManifestKind::{Title, Backup}` (Default Title, alte JSONs laden weiter), Backup-Einträge ignorieren `archived_episodes` und werden von `verify_archive` als Ordner geprüft; `Queue::retry` räumt nur manifestbekannte Backups. `JobExecutor::backup_disc` + `FfmpegExecutor` rufen das Backup statt Encode/Staging.
- Tauri: `QueueAddRequest.backup: Option<bool>`, `queue_add` prüft `check_backup_job`/`check_backup_space` und reicht das Flag in `Job.backup`; MakeMKV-Erkennung im `blocking`-Block. UI: Checkbox in `Output.svelte` (Status aus `getSettings` + `blurayStatus`), `api.ts`/`types.ts` `backup?`; `tests/ui/OutputBackup.test.ts` (3).
- `cargo fmt --check -p plattenbau-app` war vorher rot (Task_44-Zeile in `bluray_bdplus_fetch`) und ist mitformatiert.
- Bestehende Umgebungsgrenze auf macOS bleibt: `tests/archive.rs::part_files_are_used_while_writing_and_removed_on_cancel` scheitert am fehlenden FFmpeg-Sidecar (vorher genauso).
- Arbeitsweise: Task_48 lief in drei OpenCode-Phasen (Core-Funktionen → Queue/Manifest → Tauri/UI), jede Phase von Hermes geprüft und committet (`6f94cc7`, `a6a6ae6`, `6f3c4d7`); Prompts außerhalb des Repos in `~/.hermes/cache/scratch/pb_task48_{a,b,c}.md`.
