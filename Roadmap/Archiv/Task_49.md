# Task_49 – BDAV und AVCHD als Quelle

## Ziel

Aufnahme-Discs (BD-RE/BD-R mit `BDAV/`, AVCHD von Camcordern/Recordern) werden
erkannt und – wenn unverschlüsselt – als Clipfolge archiviert. Verschlüsselte
BDAV (AACS-recordable) werden nicht mit libaacs versucht, sondern verständlich
abgewiesen mit dem Hinweis auf MakeMKV (Backend) bzw. laufende
Hintergrund-Entschlüsseler. Es wird nicht behauptet, Playlists/Schnitte von
BDAV zu verstehen.

## Hintergrund (geprüft 12/2026)

- **Begriff:** „BDAV“ ist zweierlei: (1) Aufnahme-Applikationsformat für
  BD-R/BD-RE (und AVCREC auf DVD) mit Wurzel `BDAV/`; (2) Name des
  192-Byte-Transportstroms (4 B `TP_extra_header` + 188 B TS), den FFmpegs
  `mpegts`-Demuxer liest. **AVCHD ist kein BDAV**: es nutzt die BDMV-Struktur,
  auf Speicherkarten mit 8.3-Namen (`INDEX.BDM`, `PLAYLIST/*.MPL`,
  `CLIPINF/*.CPI`, `STREAM/*.MTS`), auf DVD mit langen Namen.
- **Struktur BDAV:** `BDAV/index.bdav`, `BDAV/info.bdav`, `BDAV/PLAYLIST/*.rpls`
  (Real PlayList) und `*.vpls` (Virtual PlayList), `BDAV/CLIPINF/*.clpi`,
  `BDAV/STREAM/*.m2ts`, UDF 2.5/2.6. Verschlüsselung: `AACS/MKB_RW.inf`,
  `AACS/AACS_av/Unit_Key_RW.inf`, `CPSUnit*.cci` (AACS-Recordable-Spec).
- **Bibliotheken:** libbluray 1.5.2 kann AVCHD-8.3-Namen (seit 1.0; `disc.c`
  mappt `BDMV/index.bdmv` → `BDMV/INDEX.BDM`), aber **kein BDAV** (keine
  rpls/vpls-Unterstützung im Quelltext). libaacs 0.12.0 liest nur
  `AACS/Unit_Key_RO.inf` (BD-ROM), kein AACS-recordable. FFmpeg 9.1 `mpegts`
  liest 192-Byte-Packets (`-mpegts_m2ts_mode 1` schreibt sie).
- **Wichtig:** FFmpegs `bluray:`-Protokoll ruft `bd_get_titles(…, 180)` auf —
  Titel unter 180 s werden gefiltert; kurze AVCHD-Heimclips liefern so keine
  Titel. **Nicht** unterstützt: AACS-BDAV über libaacs, 4K-AACS2-BDAV,
  8K-MMT/TLV.
- **MakeMKV** unterstützt BDAV/AVCREC seit 1.14.2 und 4K-BDAV seit 1.17.3;
  DVDFab Passkey nennt BDAV und 4K-BDAV als unterstützte Schutzsysteme.
- **Heute:** `detect_source` kennt nur `VIDEO_TS`/`BDMV`/ISO/Medien; BDAV- und
  AVCHD-Ordner enden als `Unsupported`. Kein `BDAV`-Vorkommen im Code.
- **Praxistaugliche Lösung ohne rpls-Parser:** `BDAV/STREAM/*.m2ts` numerisch
  sortieren, eine `concat`-Liste schreiben und mit FFmpeg remuxen
  (`-f concat -safe 0 -i list.txt -map 0 -c copy out.mkv`). Lokal mit zwei
  synthetischen 192-Byte-M2TS geprüft (2,02 s MKV). Grenzen ehrlich in der
  Warnung nennen: Reihenfolge = Clipnummernfolge, Schnitte/Playlists
  (rpls/vpls) und gelöschte Bereiche werden nicht berücksichtigt.

## Abhängigkeiten

- Task_47/Task_48 (MakeMKV-Backup) als Ausweg für verschlüsselte/komplexe BDAV.
- Task_42 (ISO-UDF) nicht Voraussetzung; ISO-BDAV kann zunächst abgelehnt
  werden („BDAV nur als Ordner“).

## Umsetzung (TDD)

1. `core/src/source/mod.rs`:
   - `SourceKind` um `Bdav { root: PathBuf }` und `Avchd { root: PathBuf }`
     (oder ein Variant mit `kind`) erweitern; `detect_source`: Ordner mit
     `BDAV/index.bdav` (oder `BDAV/PLAYLIST` + `BDAV/STREAM`) → `Bdav` (root ist
     der Disc-Root, auch wenn der Nutzer `BDAV/` selbst wählt); Ordner mit
     8.3-`BDMV/INDEX.BDM` (case-insensitiv) → `Avchd`; normale BDMV-Ordner
     bleiben wie bisher.
   - `Display`/Serde-freie Debug-Ausgabe ergänzen; `SourceAnalysis.file_kind`/
     UI-Texte nachziehen.
2. `core/src/bluray/bdav.rs` (neu):
   - `pub fn clips(root: &Path) -> Vec<PathBuf>`: `BDAV/STREAM/*.m2ts` (auch
     `.MTS` bei AVCHD-Fallback) – nur Dateien, numerisch nach Dateistamm
     sortiert (00001, 00002, …, 100000), Nicht-Nummerisches hinten/unberücksichtigt
     mit Warnung.
   - `pub fn is_encrypted(root: &Path) -> bool`: `AACS/MKB_RW.inf` oder
     `AACS/AACS_av/` bzw. `AACS_av/Unit_Key_RW.inf` vorhanden.
   - `pub fn concat_list(clips: &[PathBuf]) -> String`: `file '<escaped>'`-Zeilen
     (einfache Anführungszeichen verdoppeln oder Backslash-Escaping — wie im
     Rest des Codes für concat verwendet, siehe `docs/bluray.md`/Segmentpfad;
     Pfade relativ zur Listendatei oder absolut, `-safe 0`).
   - `pub fn analysis_warning(...)`-Texte:
     - unverschlüsselt: „BDAV (Recorder-Aufnahme) erkannt: Archiviert wird die
       Clipfolge (STREAM/*.m2ts) in Numerischer Reihenfolge; Schnitte/Playlists
       der Disc werden nicht ausgewertet.“
     - verschlüsselt: „BDAV mit AACS-recordable-Schutz (Unit_Key_RW.inf) –
       freie Entschlüsselung wird nicht unterstützt; MakeMKV-Backend oder
       laufender Hintergrund-Entschlüsseler nötig.“ → `BlurayProtected`-artiger
       Fehler bzw. Warnung mit Abbruch.
3. Auswertung:
   - `Bdav`-Ordner: unverschlüsselt → ein „Titel“ (oder je Clip ein Titel?)
     über `TitleInput::ConcatFiles`-artige Eingabe (pruefen, ob vorhanden; sonst
     neue `TitleInput`-Variante mit Listendatei, die Export/Queue verstehen).
     Laufzeit/Spuren über ffprobe der Liste; Kapitel: keines (Warnung).
     Verschlüsselt → Fehler/Warnung wie oben; MakeMKV-Backend (Task_48) ist
     der dokumentierte Ausweg.
   - `Avchd`: zuerst normaler Blu-ray-Weg (`bluray:`/MPLS) probieren; wenn
     libbluray keine Titel liefert oder nur Kurzclips (< 180 s) → gleicher
     Clipfolge-Weg mit Warnung („AVCHD-Kurzclips: Clipfolge statt Playlist“).
     Verschlüsselte AVCHD gibt es nicht (geschützt ist BDAV).
   - MakeMKV-Backend (`backend == makemkv`): für BDAV erlauben, sofern MakeMKV
     vorhanden; Hinweis „BDAV über MakeMKV“.
4. UI: Neue Quelle-Auswahl zeigt „BDAV-Aufnahme“/„AVCHD“; Warnungen sichtbar.
   Keine Sonder-Playlist-Auswahl.
5. Doku: `docs/bluray.md` um BDAV/AVCHD (Unterschied, Grenzen, AACS-recordable,
   Clipfolge-Heuristik, MakeMKV-Ausweg); `docs/architecture.md` Modul
   `bluray::bdav`; Prüfmatrix-Vorschlag (AVCHD-DVD, BD-RE unverschlüsselt/verschlüsselt).

## Tests

- `tests/bdav.rs` (neu):
  - Erkennung: `BDAV/index.bdav` + `STREAM` → `SourceKind::Bdav`;
    `BDAV/`-Pfad direkt → gleicher Root; `BDMV/INDEX.BDM` + `PLAYLIST` →
    `Avchd`; normaler `BDMV/index.bdmv` → unverändert `BlurayFolder`.
  - `clips`: numerische Sortierung (1, 2, 10 → 1, 2, 10; nicht lexikalisch),
    `.MTS`, ignorierte Dateien; leere Liste → Fehler/Warnung.
  - `concat_list`: Escaping von `'`, Leerzeichen, Unicode; absolut/relativ.
  - `is_encrypted`: `AACS/MKB_RW.inf`, `AACS/AACS_av/Unit_Key_RW.inf`,
    `CPSUnit*.cci`; nichts davon → false.
  - Analyse mit Fake-Runner/ffprobe-Antwort: unverschlüsselt → Titel + Warnung;
    verschlüsselt → Fehlertext nennt MakeMKV; `backend=makemkv` ohne
    Binary → Warnung, kein Crash.
- `tests/encode.rs`/`tests/export_remux.rs`-Muster: Remux einer concat-Liste
  mit echtem FFmpeg (Sidecar-abhängig, sonst übersprungen wie dort üblich):
  zwei synthetische 192-Byte-M2TS → 1 MKV mit beiden Teilen.
- UI-Test für die Quelle.Karte, falls vorhanden.

## Manuelles Prüfprotokoll

1. Unverschlüsselte BD-RE vom Recorder (BDAV): Clipfolge wird in Reihenfolge
   gerippt; Anfang/Ende gegen Abspielen am Player prüfen; Warnung bestätigt,
   dass Schnitte fehlen können.
2. AACS-verschlüsselte BDAV: klare Meldung, kein libaacs-Fehlversuch; mit
   MakeMKV-Backend: Backup/Auswertung.
3. AVCHD-DVD vom Camcorder: Titel werden erkannt (lange Clips) oder
   Clipfolge-Warnung (Kurzclips).
4. 4K-BDAV (HEVC, unverschlüsselt): Clipfolge läuft als HEVC-MKV; verschlüsselt
   → Hinweis auf MakeMKV ≥ 1.17.3.

## Risiken und Alternativen

- rpls/vpls parsen: keine öffentliche Spezifikation, kein freier Parser →
  bewusst nicht; Clipfolge ist die ehrliche Minimallösung mit Warnung.
- AACS-recordable entschlüsseln: libaacs kann es nicht; MakeMKV/DVDFab ist der
  Weg; kein eigener Krypto-Code.
- 8K-MMT/TLV bleibt außen vor.

## Quellen

- BDAV-Format: https://www.blu-ray.org.uk/2024/01/bdav-application-format.html
- AACS-Recordable-Spec: https://aacsla.com/wp-content/uploads/2019/02/AACS_Spec_BD_Recordable_0.921.pdf
- libaacs `unit_key.c` (nur BD-ROM) und libbluray `disc/disc.c` (AVCHD-8.3):
  https://code.videolan.org/videolan/libaacs , https://code.videolan.org/videolan/libbluray
- FFmpeg `mpegts.c` (192-Byte-Packets), `bluray.c` (180-s-Filter):
  https://github.com/FFmpeg/FFmpeg
- MakeMKV-Historie (BDAV 1.14.2, 4K-BDAV 1.17.3): https://www.makemkv.com/download/history
- DVDFab Passkey (BDAV/4K-BDAV): https://www.dvdfab.cn/passkey.htm


## Erkenntnisse für Folge-Agenten

- **bdav.rs:** `clips(root)` liest `BDAV/STREAM` (AVCHD: `BDMV/STREAM`, case-insensitiv `BDMV` per `child_ci`) und sortiert numerisch nach Dateistamm; `is_encrypted` prüft `AACS/MKB_RW.inf`, `AACS/AACS_av/Unit_Key_RW.inf`, `AACS/AACS_av/`, `AACS_av/Unit_Key_RW.inf`, `BDAV/CPSUnit*.cci`. `concat_list` escapet `'` wie das Segment-Concat in `source/mod.rs`/`rescue/mod.rs` (`'\''`, absolute Pfade).
- **SourceKind:** `Bdav { root }` (auch wenn der Nutzer `BDAV/` wählt → Elternordner als root), `Avchd { root }`; `Display` „BDAV-Aufnahme“/„AVCHD“. `SourceError::{BdavEncrypted, BdavNoClips}`; `SourceAnalysis.kind` = `"bdav"`/`"avchd"` (Frontend-Typ nachgezogen, `isBluray` bleibt `kind === "bluray"`).
- **Analyse Bdav:** verschlüsselt → `BdavEncrypted` (kein Runner-Aufruf); leer → `BdavNoClips`; sonst `probe_title(..., TitleInput::BluraySegments { files: clips })` – der vorhandene Segment-Weg trägt Analyse, Export und Queue, keine neue TitleInput-Variante, Kapitel eine Ebene später geleert; `BDAV_WARNING` einmal. `probe_title` ist private in `source/mod.rs`.
- **MakeMKV für BDAV:** nur bei `backend == Makemkv`: `analyze_makemkv` (auch verschlüsselt, Hinweis „BDAV über MakeMKV.“); Binary fehlt → Warnung „MakeMKV nicht gefunden – nutze den freien Weg.“ und normale Behandlung. Bei `Auto` kein MakeMKV-Versuch für BDAV. Bei verschlüsselter BDAV + `makemkv` + fehlendem Binary geht der Fehlerpfad `BdavEncrypted` ab (Meldung nennt MakeMKV; separate Warnung nicht sichtbar – in Ordnung).
- **AVCHD:** zuerst BlurayFolder-Weg; wenn er keine Titel (oder nur < 180 s, Schwelle wie FFmpegs `bd_get_titles(…, 180)`) liefert → Clipfolge-Fallback mit AVCHD-Warnung; `backend = makemkv` funktioniert über den BDAV/MakeMKV-Zweig nicht automatisch (AVCHD läuft den normalen Weg, MakeMKV nur für BDAV).
- **Doku:** `docs/bluray.md` Abschnitt 6a2, `docs/architecture.md` Abschnitt „BDAV und AVCHD“, Prüfmatrix-Nachtrag Zeilen 21–23 in `docs/bluray-verification.md`.
- Arbeitsweise: Task_49 in drei OpenCode-Phasen (Modul+Erkennung → Bdav-Analyse → AVCHD/MakeMKV/UI), Commits `ee7c5f0`, `a64a84f`, `3a87213`; Prompts in `~/.hermes/cache/scratch/pb_task49_{a,b,c}.md`. Auf macOS nicht lauffähig: FFmpeg-/DLL-abhängige Tests (bekannt).
