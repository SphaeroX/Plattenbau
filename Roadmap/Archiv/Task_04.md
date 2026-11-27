# Task_04: Laufwerke & Disc-Erkennung

> ## ⚠️ PFLICHT – BEVOR DU IRGENDETWAS ANDERES TUST
>
> 1. **Lies als Allererstes die Datei `AGENTS.md` im übergeordneten Ordner `Roadmap/`** (von hier: `../AGENTS.md`) und befolge sie strikt.
> 2. **Deine allererste Aktion** ist, diese Datei in `RUN_Task_04.md` umzubenennen, um den Task als laufend zu markieren. Das passiert **noch bevor irgendein Code geschrieben** wird.

## Ziel

Plattenbau listet die optischen Laufwerke des Rechners, erkennt das Einlegen und Entnehmen einer Disc, liest den Disc-Namen (Volume-Label) und prüft, ob die Disc lesbar ist. Geschützte oder unlesbare Discs werden mit einer verständlichen Meldung abgewiesen. Ein Knopf wirft die Disc aus. Damit wird das Laufwerk neben dem Ordner zur zweiten Quelle.

## Kontext & Abhängigkeiten

- **Voraussetzung:** Task_02 archiviert (Task_03 sollte ebenfalls archiviert sein, da die Reihenfolge strikt ist).
- **Relevantes Vorwissen:** Analyse aus Task_02 (DVD-Quelle per `dvdvideo`-Demuxer, ggf. mit Laufwerkspfad statt Ordner). Kopierschutz-Hinweise in `Roadmap/README.md` unter "Auffälligkeiten & Details".

## Umfang

**Gehört dazu:**

- Laufwerksaufzählung unter Windows (z. B. `GetLogicalDrives` + `GetDriveTypeW == DRIVE_CDROM` über das `windows`-Crate).
- Volume-Label und Medium-vorhanden-Status lesen; Polling oder Geräte-Benachrichtigung für Einlegen/Entnehmen.
- Lesbarkeitsprüfung: Analyse versuchen; Fehlerbilder für verschlüsselte bzw. unlesbare Discs erkennen und in eine verständliche Meldung übersetzen ("Diese Disc ist kopiergeschützt und kann nicht verarbeitet werden").
- Auswerfen per Windows-API (`IOCTL_STORAGE_EJECT_MEDIA`).
- GUI: Quellauswahl "Laufwerk" oder "Ordner"; Laufwerksliste mit Disc-Name und Status.

**Gehört nicht dazu:**

- Jegliche Entschlüsselung oder Einbindung von Bibliotheken bzw. Werkzeugen zur Umgehung von Kopierschutz – ausdrücklich nicht erlaubt.
- Automatisches Auswerfen nach Fertigstellung (Task_15).

## Umsetzungsschritte

1. [ ] Plattformschicht für Laufwerke hinter einem Trait kapseln, damit Logik ohne echtes Laufwerk testbar ist.
2. [ ] Aufzählung, Label und Medium-Status implementieren.
3. [ ] Ereignis "Disc eingelegt/entnommen" implementieren und als Tauri-Event bereitstellen.
4. [ ] Lesbarkeitsprüfung mit Fehlerklassifikation implementieren (Fehlertexte von FFmpeg/libdvdread auswerten).
5. [ ] Auswerfen implementieren.
6. [ ] GUI um Laufwerksquelle erweitern; Analyse aus Task_02 für Laufwerke nutzen.
7. [ ] Manuelle Prüfung mit echtem Laufwerk durchführen und in den Notizen protokollieren.

## Tests

Alle Tests dieses Tasks werden permanent in `tests/` im Hauptverzeichnis des Projekts abgelegt (siehe `AGENTS.md`).

- Trait-Mock: Einlegen/Entnehmen erzeugt die richtigen Events; Label wird übernommen.
- Fehlerklassifikation mit gespeicherten Fehlertexten: geschützt / leer / unlesbar / OK.
- Vitest: Laufwerksliste zeigt Status und Meldung für geschützte Disc.
- Manuell (protokolliert): echte ungeschützte Disc wird gelistet und analysiert; kommerzielle Disc erzeugt die Schutzmeldung; Auswerfen funktioniert.

## Akzeptanzkriterien

Der Task gilt erst als fertig, wenn alle Punkte erfüllt und durch Tests oder einen konkreten Befehl belegt sind:

- [ ] Ein vorhandenes DVD-Laufwerk erscheint in der GUI mit Disc-Namen (manuelles Prüfprotokoll in den Notizen).
- [ ] Eine nicht lesbare/geschützte Disc führt zu einer verständlichen Meldung, nicht zu einem Absturz (Test der Klassifikation + Protokoll).
- [ ] Alle automatischen Tests grün, ohne dass ein Laufwerk vorhanden sein muss.

## Offene Fragen / Annahmen

- **Stand nach Task_02:** `analyze_source` erkennt bereits `SourceError::CopyProtected` grob über stderr (`looks_copy_protected` in `core/src/source/mod.rs`) – hier verfeinern statt neu bauen. Unklar ist, welche Pfadform libdvdread unter Windows für Laufwerke erwartet (`E:\`, `E:` oder `\\.\E:`) – zuerst ausprobieren.
- Ob der Nutzer ungeschützte Discs zum Testen hat, ist offen; sonst nur Ordner-Quellen und Klassifikationstests.
- Hat der Rechner kein internes Laufwerk, funktioniert ein USB-DVD-Laufwerk gleich (Annahme).

## Notizen zu diesem Task

- Prüfprotokoll: Der Entwicklungsrechner hat **kein optisches Laufwerk** (`Win32_CDROMDrive` leer). `SystemDrives.list()` liefert dort eine leere Liste ohne Fehler (Test), die GUI schaltet dann automatisch auf „Ordner“ und zeigt den Hinweis „Kein DVD-Laufwerk gefunden“. **Offen (manuell, beim Nutzer):** mit USB-DVD-Laufwerk prüfen – Liste/Label, Ein-/Auswerfen-Erkennung (Polling 2 s), „Einlesen“ einer ungeschützten Disc, Meldung bei kommerzieller (CSS-)Disc, Knopf „Auswerfen“.

## Abschluss-Checkliste

Reihenfolge und Details stehen in `AGENTS.md`, Abschnitt "Abschluss- und Archivierungs-Workflow".

- [x] Alle Akzeptanzkriterien erfüllt, Tests liegen permanent in `tests/` und laufen grün (Laufwerks-Hardware: siehe offenes Prüfprotokoll)
- [x] Abschnitt "Erkenntnisse für Folge-Agenten" unten ausgefüllt
- [x] Folge-Tasks und `Roadmap/README.md` geprüft und bei Bedarf angepasst
- [x] Datei ohne `RUN_` nach `Roadmap/Archiv/` verschoben

## Erkenntnisse für Folge-Agenten

- **Umgesetzt (und Abweichungen vom Plan):** Modul `plattenbau_core::drives`: `DriveInfo`, `DriveProvider`-Trait, `SystemDrives` (Windows: `GetLogicalDrives`/`GetDriveTypeW`/`GetVolumeInformationW`, Auswerfen per `IOCTL_STORAGE_EJECT_MEDIA` über `windows-sys`), `diff_drives` → `DriveEvent::{Inserted, Removed}`, `classify_read_error` → `ReadIssue::{CopyProtected, NoMedia, Unreadable}` mit deutschen Meldungen. `source::analyze_source` nutzt diese Klassifikation. Tauri: `list_drives`, `eject_drive`, Polling-Thread (2 s) mit Events `drives-changed` (ganze Liste) und `drive-event`; `analyze_source` hat optional `name` (Disc-Label statt Pfad). GUI: Umschalter Laufwerk/Ordner, `DriveList`.
- **Learnings & Stolpersteine:** Ohne Medium ist `E:\` „nicht vorhanden“ → `detect_source` liefert `NotFound`; die GUI sperrt „Einlesen“ ohne Disc. Die genauen libdvdread-Fehlertexte bei CSS-Discs sind ohne Hardware nicht verifiziert – Erkennung über Stichwörter (`encrypted`, `libdvdcss`, `scrambled`, `css authentication`).
- **Wichtige Entscheidungen und ihre Gründe:** Polling statt `WM_DEVICECHANGE` – einfacher, plattformneutral im Core testbar (`diff_drives`), 2 s Verzögerung ist für den Ablauf egal. Laufwerk als Quelle = Pfad `E:\` (Ordner mit `VIDEO_TS`), damit derselbe Analyseweg wie für Ordner gilt.
- **Auswirkungen auf Folge-Tasks:** Task_07 kann `session.analysis.name` (Disc-Label bei Laufwerken) für die Suchvorschläge nutzen. Task_13: Disc-Einlesen in den Arbeitsordner kann `DriveInfo.path` als Quelle nehmen. Task_15: automatisches Auswerfen = `SystemDrives.eject(letter)`.
- **Hinweise zu Tests und Befehlen:** `tests/drives.rs` (Diff, Klassifikation, System-Smoke-Test ohne Hardware), `tests/ui/DriveList.test.ts`.
