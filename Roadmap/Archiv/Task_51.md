# Task_51 – UHD-Laufwerksprofil (read-only): AACS2/BEE-Fähigkeit, LibreDrive-Zustand korrekt lesen

## Ziel

Plattenbau zeigt für das verwendete Laufwerk ein **read-only** Profil:
Hersteller/Modell/Revision/Firmware-Datum, AACS-Feature (AACS-Version,
Bus-Encryption-Unterstützung, AGID-Anzahl), aktuelle Disc-Profile und – falls
MakeMKV installiert ist – den LibreDrive-Zustand korrekt („Enabled“,
„Possible, not yet enabled“, „Possible (with patched firmware)“, „Unavailable“,
„Unbekannt“). Die heute fehlerhafte Erkennung (`libredrive_state` macht aus
„Possible, not yet enabled“ ein „Available“) wird behoben. Plattenbau lädt
keinen Mikrocode, liest SDF.bin nicht selbst, flasht keine Firmware und
behauptet nie „LibreDrive aktiv“, wenn es nur nicht prüfbar ist.

## Hintergrund (geprüft 12/2026)

- **LibreDrive ist kein Standardzustand des Laufwerks**, sondern ein von
  MakeMKV/LibDriveIO in den flüchtigen Laufwerksspeicher geladener Mikrocode;
  die Auswahl/Zustände stammen aus den SDF-Blobs (SDF.bin). Über Standard-MMC
  gibt es keinen Befehl „Gib mir deinen LibreDrive-Status“; ohne MakeMKV ist
  der Zustand **nicht** entscheidbar (`Unknown`), nicht „Unavailable“.
- **SDF ist keine Key-DB**: Master-Blob fingerprintet die Firmware per Hash,
  pro Firmware ein Blob mit Entrypoints/Mikrocode (u. a. Bus-Encryption aus,
  VID lesbar); Laden nur in den RAM. SDF-Format/Versionen sind undokumentiert
  und wechseln (0x007B, 0x007E, 0x00A6 …). Befehle wie `makemkvcon f --info`,
  `f -l`, `f -d D: dump`, `f -d D: rawflash` sind MakeMKV-/SDFtool-Sache.
  **Nicht Teil dieser App.**
- **Heutiger Bug:** `bluray::uhd::libredrive_state(events)` (Substring-Test):
  jede „libredrive“-Meldung, die nicht „not possible/not available/unavailable“
  enthält, gilt als `Available`. Die Zeile „Status: Possible, not yet enabled“
  wird damit falsch als verfügbar gelesen. Ebenso fehlen
  „Possible (with patched firmware)“ und „Firmware support: No“.
  `libredrive_events` liest `makemkvcon --robot info disc:9999`; für belastbare
  SDF-Evidenz gibt es `makemkvcon f -d <id> --info` („SDF.bin version“,
  „Drive Tool SDF present“, „Status: …“). Beides nur Text — kein Ersatz für
  eigene Geräteabfrage, aber Korrektur und Zusatzquelle.
- **Drei Achsen getrennt halten:** (1) UHD-/AACS2-Laufwerk, (2) LibreDrive-Zustand,
  (3) Bus Encryption (BEE/BEC/RDK, siehe Task_46). „LibreDrive Enabled“ heißt
  nicht automatisch UHD-fähig, und ein AACS2-Laufwerk ist nicht automatisch
  LibreDrive-fähig.
- **Frei lesbar über MMC/SCSI** (libaacs `mmc.c` zeigt die Befehle):
  INQUIRY (Vendor, Product, Revision), Firmware-Datum über Feature 0x010C,
  Seriennummer 0x0108 (kann leer/gesperrt sein), GET CONFIGURATION Feature
  **0x010D** (AACS): Antwort hat 8 Byte Header, dann Deskriptor:
  `AACS active` = `buf[2+8] & 1`, `Binding Nonce generation` = `buf[4+8] & 1`,
  **`Bus encryption support` = `buf[4+8] & 2`**, `read drive cert` =
  `buf[4+8] & 0x10`, `AACS version` = `buf[7+8]` (libaacs warnt ab > 1
  „unsupported AACS2 drive detected“), `AGID count` = `buf[6+8] & 0xf`;
  Current Profile (z. B. BD-ROM) und Media-Present. Das **Laufwerkszertifikat**
  (92 B, Byte 1 Bit 0 = BEC) ist nur nach AACS-Challenge lesbar; ohne sie
  bleibt BEC beim Feat 0x010D-Wert bzw. `Unknown`.
- **INQUIRY-Modell ist nicht die Mechanik**: externe Gehäuse melden oft
  OEM-/Pioneer-Strings. Statische Firmware-/Modelltabellen („flashen“,
  „Native/Friendly/Flashable“) altern mit jedem SDF-Update → **nicht** in die
  App einbauen; höchstens ein Hinweis mit Quellenlink (MakeMKV-Forum,
  DVDFab-Guide) im Doku-/Hilfetext.
- Windows: `IOCTL_SCSI_PASS_THROUGH` (kein Admin nötig, Lese-/Schreibzugriff
  auf das Gerät); `windows-sys` ist mit `Win32_System_Ioctl` bereits in den
  Ziel-Abhängigkeiten (`Cargo.toml`). macOS/Linux: nur Fakes/`Unsupported`.

## Abhängigkeiten

- Task_46 (BEE/BEC/RDK-Datenmodell, `bus_encryption_risk`), Task_42 (ISO-
  Marker; Laufwerksprofil unabhängig).
- Task_48/Task_49 (MakeMKV-Backend/BDAV) profitieren vom korrekten
  LibreDrive-Zustand.

## Umsetzung (TDD)

1. `core/src/bluray/uhd.rs` — `LibreDriveState` ersetzen durch
   `pub enum LibreDriveState { Enabled, PossibleNotEnabled, PossiblePatchedFirmware, Unavailable, Unknown }`
   (Default `Unknown`) und
   `pub fn libredrive_state(events: &[RobotEvent]) -> LibreDriveState`
   zeilenweise auswerten (getrimmt, case-insensitive):
   - „status: enabled“ (aber nicht „not yet enabled“) → `Enabled`
   - „possible, not yet enabled“ → `PossibleNotEnabled`
   - „possible (with patched firmware)“ → `PossiblePatchedFirmware`
   - „firmware support: no“ / „not possible“ / „not available“ /
     „not supported“ / „unavailable“ → `Unavailable`
   - Zeile ohne LibreDrive-Bezug überspringen; keine passende Zeile → `Unknown`.
   - Kommentar im Code: diese Strings stammen aus MakeMKV/SDF und sind
     undokumentiert → Änderungen dort sind möglich, Tests decken die bekannten
     Varianten ab. `Available`-Nutzer (Task_46/`level_with`, `source/mod.rs`,
     `types.ts`, UI) auf `Enabled` umstellen; `level_with` prüft `Enabled`.
   - `libredrive_events`: zusätzlich optional `makemkvcon f -d <laufwerk>
     --info` versuchen (nur wenn Laufwerk + MakeMKV vorhanden; Fehler → leere
     Liste), damit die SDF-Strings im Diagnosebericht landen (gekürzt).
2. Neues Modul `core/src/drives/` bzw. `core/src/drives.rs` erweitern:
   - `pub enum ScsiDirection { In, Out }`, `pub trait ScsiTransport { fn transfer(&self, cdb: &[u8], dir: ScsiDirection, data: &mut [u8]) -> Result<usize, ScsiError>; }`
     (reine Schnittstelle, in Tests gefälscht).
   - `pub struct DriveProfile { pub vendor: String, pub product: String, pub revision: String, pub firmware_date: Option<String>, pub serial: Option<String>, pub aacs_version: Option<u8>, pub aacs_active: Option<bool>, pub bus_encryption_support: Option<bool>, pub read_drive_cert: Option<bool>, pub agid_count: Option<u8>, pub current_profile: Option<u16> }`
   - `pub fn read_profile(t: &dyn ScsiTransport) -> Option<DriveProfile>`:
     INQUIRY (EVPD=0, 36 B: Vendor @8..16, Product @16..32, Rev @32..36,
     Strings getrimmt), GET CONFIGURATION mit Feature 0x010C (Firmware-Datum
     4-stellig), 0x0108 (Serial), 0x010D (obiges Layout). Antwortlänge: lieber
     längere Puffer (z. B. 32 B) und mit den beobachteten Offsets arbeiten;
     Tests mit synthetischen Antwortbytes. Fehlende Features → `None`-Felder,
     kein Fehler.
   - Windows-Implementierung `WindowsScsi` (cfg(windows)): `IOCTL_SCSI_PASS_THROUGH`
     über `DeviceIoControl` auf `\\.\E:` (Laufwerksbuchstabe aus `drives.rs`),
     mit `windows-sys`; Länge/Timeout prüfen; keine Schreibbefehle.
   - Auf Nicht-Windows: `read_profile` nicht anbieten (None/Unsupported).
3. Diagnose/UI: Neuer Abschnitt „Laufwerk“ im Diagnosebericht (Modell,
   Firmware, AACS-Version, Bus-Encryption-Unterstützung, Profil, LibreDrive-
   Text). In der UHD-Statuskarte die Achsen getrennt ausgeben:
   „Laufwerk: AACS2/BEE-fähig? …“, „LibreDrive: Enabled/Possible/Unbekannt“,
   „Bus Encryption: BEE … BEC … RDK-Cache …“. Keine Floskel „UHD-fähig“ ohne
   Beleg; „möglicherweise UHD-fähig“ nur mit Quellenhinweis in der Doku.
4. Doku: `docs/bluray.md` Abschnitt 6b/„UHD“: was LibreDrive ist (RAM-Mikrocode
   aus SDF), warum ohne MakeMKV nicht erkennbar, was Feature 0x010D liefert,
   Grenzen (kein SDF-Parsing, kein Firmware-Flash, kein Crossflash; Risiko
   Bootloader; Links auf MakeMKV-Forum/DVDFab UHD Drive Tool nur als Text);
   Auffälligkeiten/Task_30-Erkenntnisse zu `LibreDriveState` aktualisieren.

## Tests

- `tests/uhd.rs`: alle Zustände aus Meldungslisten (inkl. „Status: Possible,
  not yet enabled“ → `PossibleNotEnabled`, „Possible (with patched firmware)“,
  „Firmware support: No“, „Status: Enabled“, keine Zeile → `Unknown`,
  gemischte Reihenfolge mit mehreren Zeilen → erste einschlägige zählt);
  `level_with`/Backend-Vorrang mit neuem Enum; `tests/bluray_capability.rs`
  anpassen.
- `tests/drives.rs` (bzw. neue `tests/drive_profile.rs`): Fake-`ScsiTransport`
  mit synthetischen Antworten:
  - INQUIRY: Vendor „ASUS“, Product „BW-16D1HT“, Revision „3.10“.
  - 0x010D: AACS-Version 1/Bus encryption 0, Version 2/Bus encryption 1,
    AGID 4; AACS active 0 → `aacs_active = Some(false)`; fehlendes Feature →
    `None`-Felder.
  - 0x010C Firmware-Datum „20190101“, 0x0108 Serial leer.
  - 32-Bit-/16-Bit-Offsets aus den Testbytes gegen die Erwartung prüfen
    (Offsets dokumentieren!).
  - Keine Schreib-CDZ im Transport (Fake protokolliert CDBs, Test prüft nur
    INQUIRY/GET CONFIGURATION).
- `tests/bluray_diagnostics.rs`: Profil/Diagnose-Text enthält Werte, keine
  erfundenen Aussagen bei fehlendem Transport.

## Manuelles Prüfprotokoll

1. Windows mit internem Blu-ray-Laufwerk: Diagnose zeigt Modell/Firmware/
   AACS-Feature wie `sg_inq`/libaacs-Log; Vergleich mit MakeMKV `f --info`.
2. MakeMKV installiert, LibreDrive nicht aktiv: Meldung „Possible, not yet
   enabled“ → UI zeigt nicht „Enabled“.
3. MakeMKV installiert, LibreDrive aktiv: Status „Enabled“ → UI zeigt es und
   das Backend nutzt es; Gegenprobe mit einer UHD-Disc.
4. Kein Laufwerk/kein Windows: Diagnose ohne Laufwerksabschnitt, kein Fehler.

## Risiken und Alternativen

- SDF-Strings können sich mit MakeMKV-Updates ändern → Tests kennen gängige
  Formen, unbekannte Zeile ergibt `Unknown` (nie stillschweigend `Enabled`).
- Kein SDF-Parsing, kein Flash, kein Crossflash, keine Mikrocode-Injektion:
  undokumentiert, teils lizenzrechtlich unklar, risikoreich (Bootloader).
- Firmware-Tabellen („flashbar“) bewusst nicht in der App: veralten mit jedem
  SDF-Update; Verweis auf MakeMKV-Forum/DVDFab im Doku-Text genügt.
- Alternate ohne eigene SCSI-Abfrage (nur MakeMKV-Text) wäre kleiner, macht
  aber die Anzeige von „LibreDrive unbekannt“ nicht ehrlicher; die Abfrage
  ist read-only und bleibt ohne Adminrechte.

## Quellen

- MakeMKV-Forum „What is LibreDrive?“ (SDF, RAM-Mikrocode):
  https://forum.makemkv.com/forum/viewtopic.php?t=18856
- MakeMKV-Forum `makemkvcon f --help`/sdftool: https://forum.makemkv.com/forum/viewtopic.php?t=26750 ,
  https://forum.makemkv.com/forum/viewtopic.php?t=25079
- MakeMKV-Forum SDF-Info/Statusstrings: https://forum.makemkv.com/forum/viewtopic.php?t=24022 ,
  https://forum.makemkv.com/forum/viewtopic.php?t=42823
- MakeMKV-Forum „Enabled ≠ UHD-fähig“: https://forum.makemkv.com/forum/viewtopic.php?t=42314
- libaacs `mmc.c` (Feature 0x010D, AACS-Version, Bus-Encryption-Support,
  AGID, Drive-Cert) und `aacs.c` (AACS2-Abbruch):
  https://code.videolan.org/videolan/libaacs/-/blob/0.12.0/src/libaacs/mmc.c
- Microsoft `IOCTL_SCSI_PASS_THROUGH`:
  https://learn.microsoft.com/en-us/windows-hardware/drivers/ddi/ntddscsi/ni-ntddscsi-ioctl_scsi_pass_through
- DVDFab UHD Drive Tool / Firmware-Guide (nur als Hintergrund):
  https://www.dvdfab.cn/uhd-drive-tool.htm ,
  https://www.dvdfab.cn/technology/uhd-drive-firmware-downgrade-crossflash.htm


## Erkenntnisse für Folge-Agenten

- `LibreDriveState` (`serde` camelCase): `Enabled`, `PossibleNotEnabled`, `PossiblePatchedFirmware`, `Unavailable`, `Unknown` (Default). `classify_libredrive_line` prüft in dieser Reihenfolge: Unavailable-Phrasen → patched firmware → „possible, not yet enabled“ → „status: enabled“ (ohne „not yet enabled“) → „libredrive … possible“ (MSG:5032) als `PossibleNotEnabled`. `libredrive_events(runner, exe, root)` nimmt den Root, um die Laufwerks-ID aus dem `info disc:9999`-Listing (DRV-Zeile) zu holen, und fragt dann `makemkv::drive_info_command(exe, letter)` (`f -d <letter> --info`) ab; dessen Text wird über `makemkv::plain_events` zu `RobotEvent::Message`. Fehler werden ignoriert. `level_with`/Backend-Vorrang prüfen `Enabled`; Achtung: `auto` wählt MakeMKV für UHD nur noch bei `bus_encryption_risk` oder `Enabled` (bei BEE-Discs greift das Risiko, sobald Unit Keys fehlen).
- `core/src/drive_profile.rs`: `DriveProfile` (Serialize camelCase) + `read_profile(&dyn ScsiTransport)`; Offset-Tabelle: INQUIRY 36 B (Vendor 8..16, Product 16..32, Rev 32..36); GET CONFIG RT=0 Current Profile u16 @6..8; RT=2 mit Feature-Code in CDB[3..5]: Antwort 8 B Header + Deskriptor ab Byte 8, 0x010D: active `buf[10]&1`, Bus Encryption `buf[12]&2`, Read Drive Cert `buf[12]&0x10`, AGID `buf[14]&0xf`, Version `buf[15]`; 0x010C ASCII ab Byte 8 (`YYYYMMDD` → `YYYY-MM-DD`); 0x0108 ASCII, leer → None. CDB-Whitelist nur 0x12/0x46, Richtung In. `system_profile(letter)` akzeptiert `"E:"` und `"E"`; außerhalb Windows `None`. Windows-Code ist `cfg(windows)` und wurde nur in einem temporären Minimal-Crate gegen `x86_64-pc-windows-msvc` typgeprüft (`cargo check --target` scheitert auf macOS an `ring`/Windows-SDK). Cargo.toml: `windows-sys`-Feature `Win32_Storage_IscsiDisc` ergänzt.
- Diagnose: `Diagnostics.drive_profile` + `libredrive` (Option), im Tauri-Command `bluray_diagnostics` aus dem gewählten/first drive (`system_profile`) bzw. aus MakeMKV-Events gefüllt; Textabschnitt „Laufwerk“ nur mit Profil, keine erfundenen Zeilen. UI: `UhdStatus.svelte` (neu) mit Achsen „Laufwerk“, „LibreDrive“, „Bus Encryption“ (BEE an/aus/unbekannt, RDK-Cache, BEE-fähig), eingebunden in `BlurayStatus.svelte` und `NewDisc.svelte`.
- Offen/manuell: Abgleich unter Windows mit echtem Laufwerk (`sg_inq`, `makemkvcon f --info`); auf macOS nur Fakes. Prüfmatrix unverändert leer.
