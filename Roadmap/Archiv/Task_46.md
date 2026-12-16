# Task_46 – AACS-Zustand korrekt ausweisen: MKBv82, Bus Encryption (BEE/BEC), RDK-Cache

## Ziel

Die AACS-Lage einer Disc und eines Laufwerks wird faktisch richtig und ohne
Vermutungen angezeigt:

- Die MKB-Version („MKBv82“) wird bei **jeder** AACS-Blu-ray gemeldet, nicht
  nur im UHD-Zweig, und heißt korrekt MKB-Version, nicht „AACS-Version“.
- Bus Encryption wird aus den echten Flags abgeleitet: **BEE** aus
  `AACS/Content000.cer` Byte 1 Bit 7, **BEC** (Laufwerk) nur, wenn bekannt
  (Feature 0x010D oder Laufwerkszertifikat); **RDK-Cache** von libaacs wird
  gefunden und angezeigt. `unit_keys_known` gilt nicht mehr als Freifahrt für
  Bus Encryption.
- Die Doku („RDK-Caching in KEYDB/libaacs“) wird korrigiert: RDK liegt nie in
  der KEYDB, sondern im libaacs-Keycache.
- Host-Zertifikat-Status wird **nicht** behauptet (libaacs hat keinen
  öffentlichen Getter); es wird nur erklärt, was belegbar ist (MKB-Version,
  AACS-Generation, BEE/BEC/RDK).

## Hintergrund (belegt, Stand 12/2026)

- **MKB-Version:** Record 0 der `AACS/MKB_RO.inf` ist 12 Bytes:
  `10 00 00 0C`, MKB-Typ BE32 @4, Version BE32 @8. Version 82 (= 0x52) ist
  „MKBv82“ — die MKB-Version, **nicht** die AACS-Spezifikationsversion und
  nicht AACS 1 vs. 2. AACS 1 vs. 2.0 vs. 2.1 steckt im MKB-**Typ**:
  `0x00031003`/`0x00041003`/`0x000A1003` (AACS 1), `0x48141003` (AACS 2.0),
  `0x48151003` (AACS 2.1). Genau diese Werte nutzt libaacs (`mkb.h`).
  AACS v82 kam mit MakeMKV 1.18.0 (04/2025); MKBv82 kommt auch auf normalen
  Blu-rays (AACS 1) vor. Heute hängt `uhd::v82_hint` nur am UHD-Zweig und
  `UhdInfo.aacs_version` ist der MKB-Versionswert (Fehlbenennung).
- **BEE** (Bus Encryption Enabled, Disc-Eigenschaft): `AACS/Content000.cer`
  Byte 0 = Zertifikatstyp (`0x00` AACS 1, `0x10` AACS 2), Byte 1 Bit 7 =
  `bus_encryption_enabled_flag` (libaacs `content_cert.c:95`). Ohne Signatur-
  prüfung ist das nur ein Hinweis; die App hat kein libaacs-Handle im Preflight.
  `Content001.cer` = Layer 1 usw.; die App liest nur `Content000.cer`.
- **BEC** (Bus-Encryption-fähiges Laufwerk): Feature 0x010D („AACS“) im
  MMC-GET-CONFIGURATION liefert AACS-Version (Byte), „Bus encryption support“-
  Flag, AGID-Anzahl; AACS-Version > 1 bedeutet AACS-2-fähiges Laufwerk. Das
  Laufwerkszertifikat (92 B, nur nach AACS-Auth lesbar) hat Byte 1 Bit 0 = BEC.
  Beides ist **nicht** im Image/Ordner enthalten; ohne Laufwerksabfrage bleibt
  BEC `Unknown`. (`drives.rs` liest heute keine MMC-Features; das ist optionaler
  Teil dieser Aufgabe, siehe Schritt 4.)
- **RDK** (Read Data Key): libaacs erhält sie per SCSI `READ DATA KEYS` (16 B)
  und entschlüsselt damit die Bus-Schicht (2048-B-Sektoren, 16 B Header, Rest
  AES). Cache ist **nicht** die KEYDB, sondern der libaacs-Keycache:
  `_read_read_data_key` ruft `keycache_save("rdk/<hex(20-Byte-drive_cert_hash)>",
  disc_id, …)`; `_keycache_file` schreibt nach
  `<file_get_cache_home()>/aacs/rdk/<40-Hex-Cert-Hash>/<40-Hex-Disc-ID>`
  (16 Bytes Inhalt). KEYDB kennt Disc-ID, D, M, I, B, V, P, T, U — **kein**
  RDK-Feld. Eine RDK ist laufwerksspezifisch (pro Laufwerkszertifikat) und
  gehört nie in eine geteilte KEYDB.
- **AACS2-Grenze:** libaacs parst AACS2-Certs/Unit-Key-Dateien und nutzt
  bekannte Keys (VUK/Unit-Keys), kann den Media Key bei AACS2 aber nicht aus
  dem MKB ableiten (`_calc_mk` → `AACS_ERROR_UNSUPPORTED_DISC`). Für AACS 2.1
  („FMTS“) gibt es keinen Pfad; `.fmts`-Dateien unter `BDMV/STREAM` plus
  MKB-Typ `0x48151003` sind der Marker. `AACS_ERROR_CERT_REVOKED = -5` aus
  `aacs_open_device` bedeutet abgelehntes Host-Zertifikat **oder**
  Bus-Encryption-Mismatch — kein Beweis für Widerruf. `aacs_get_hrl`/`_drl`
  liefern gecachte Sperrlisten (Ranges 2 B + ID 6 B), nicht den eigenen
  Zertifikatsstatus; der interne `mkb_host_cert_is_revoked()` ist nicht
  exportiert.
- **Heutige Code-Stellen mit Fehlern/Unschärfen:**
  - `core/src/bluray/uhd.rs::inspect_with`: `bus_encryption_risk: !unit_keys_known`
    und `inspect_resolved`; `UhdInfo.aacs_version` (= MKB-Version);
    `v82_hint(version)`.
  - `core/src/source/mod.rs` (UHD-Zweig): `u.bus_encryption_risk = !u.unit_keys_known
    && u.libredrive != Available`; `v82_hint` nur dort; Warnungstext
    „UHD: über MakeMKV …“.
  - `docs/bluray.md` (Tabelle/Abschnitt UHD): „RDK-Caching in KEYDB/libaacs“.
  - `core/src/bluray/mod.rs::mkb_header` liest Typ/Version bereits richtig
    (aber Typ nur als `AacsGeneration`, nicht 2.0 vs. 2.1).

## Abhängigkeiten

- Task_42 für ISO-Content-Cert (BEE auch aus dem Image).
- Task_51 (UHD-Laufwerksprofil) baut auf der BEC-Erkennung auf; diese Aufgabe
  legt nur die Datenmodell-Felder und die Disc-Seite fest.

## Umsetzung (TDD)

1. `core/src/bluray/mod.rs`:
   - `pub enum AacsVersion { Aacs1, Aacs20, Aacs21, Unknown }` (oder
     Erweiterung von `AacsGeneration` mit `Aacs21`; bestehende Aufrufer
     anpassen). `mkb_header` liefert `MkbHeader { version, generation }` mit
     `0x48141003 → Aacs20`, `0x48151003 → Aacs21`, sonst `Aacs1`.
   - `pub struct ContentCert { pub generation: Option<AacsGeneration>, pub bus_encryption_enabled: bool }`,
     `pub fn content_cert(root) -> Option<ContentCert>` (Byte 0/Byte 1 Bit 7;
     kurze Dateien → `None`; kein Signaturcheck, im Doku-Text als „Flag laut
     Datei, ohne Signaturprüfung“ kennzeichnen).
   - `BlurayDiscInfo` bekommt `bus_encryption_enabled: bool` und
     `aacs_generation`/MKB-Details; `inspect` + `inspect_iso` (Task_42) füllen.
2. `core/src/bluray/uhd.rs`:
   - `UhdInfo.aacs_version` → `pub mkb_version: Option<u16>` umbenennen (alle
     Nutzer, Tests, `types.ts`, Diagnose); neues Feld
     `pub bus_encryption_enabled: bool` (aus Content-Cert),
     `pub read_data_key_cached: bool` (siehe 3), `pub bus_encryption_capable:
     Option<bool>` (laufwerksseitig, Default `None`).
   - `bus_encryption_risk` neu definieren: `true`, wenn BEE gesetzt **und**
     weder LibreDrive `Available` **und** keine gecachte RDK **und** BEC nicht
     ausdrücklich `Some(false)` (dann ist es kein Bus-Encryption-Problem,
     sondern das Laufwerk ignoriert die Bus-Schicht). Unit Keys ändern daran
     nichts.
   - `LibreDriveState::decide(...)`-Reinheit herstellen, siehe Task_51;
     hier nur die Signatur nicht kaputtmachen.
3. `core/src/bluray/setup.rs` (oder neues `bluray/rdk.rs`):
   - `pub fn rdk_cached(cache_home: &Path, drive_cert_hash: &str, disc_id: &str) -> bool`:
     prüft `<cache_home>/aacs/rdk/<40-hex>/<40-hex>` auf Existenz und Größe 16 B.
     Die Cert-Hash ist **nur** nach Laufwerksauthentifizierung bekannt; ohne
     Laufwerk/drive_cert_hash ist `read_data_key_cached = false` (Unknown, kein
     Blocker). Die Suche nach der Datei nur anbieten, wenn der Hash vorliegt
     (z. B. aus einem späteren Task_51-Laufwerksprofil); hier reine Funktion.
   - Keine Schreibzugriffe auf `rdk/`.
4. Optional (klein, wenn ohne Laufwerk testbar): `drives.rs` erweitert um ein
   injizierbares MMC-Profil `AacsDriveFeatures { aacs_version: Option<u8>,
   bus_encryption_support: bool }`; Windows-Pfad über `IOCTL_SCSI_PASS_THROUGH`
   (GET CONFIGURATION, Feature-Code `0x010D`, response parsing) mit Fakes
   testbar. Auf macOS/Testumgebung nur Fake-Daten; kein echter Laufwerkscode.
   (Falls das zu weit führt: nur das Datenmodell, die echte Abfrage in Task_51.)
5. `core/src/source/mod.rs`:
   - `v82_hint` (Text: „MKBv82 erkannt – ältere MakeMKV (< 1.18.0) und libaacs
     können diese Discs nicht lesen; MakeMKV aktualisieren oder KEYDB-Eintrag
     nutzen.“) für **jede** Blu-ray mit `mkb_version >= 82` ausgeben, nicht
     nur bei UHD.
   - UHD-Warnungen: BEE/BEC/RDK getrennt nennen („Bus Encryption aktiv (BEE),
     Laufwerk bus-encryption-fähig (BEC), keine RDK im Cache → nur LibreDrive
     oder RDK-Cache hilft“). Fehlt BEC-Info: entsprechend offener Wortlaut.
   - Ablauf für UHD bleibt: MakeMKV vorziehen, Bus-Encryption-Abbruch nur,
     wenn `bus_encryption_risk`; `BlurayProtected(BusEncryption)`-Meldung um
     die konkrete Lage ergänzen.
6. Diagnose: `DiscInfo` um `mkb_version`, `aacs_generation`,
   `bus_encryption_enabled`, `read_data_key_cached` ergänzen; Text nennt sie.
   Keine Schlüssel, keine Zertifikate.
7. Doku:
   - `docs/bluray.md`: Abschnitt „6b“/Tabelle korrigieren (MKB-Version ≠
     AACS-Version; BEE/BEC/RDK-Cache; RDK nie in KEYDB; Host-Zertifikat-Status
     nicht öffentlich abfragbar; AACS 2.1/FMTS); „RDK-Caching in KEYDB/libaacs“
     ersetzen.
   - `Roadmap/README.md`-Auffälligkeiten (UHD-Zeile) ggf. präzisieren.
   - UI-Texte deutsch; `types.ts` nachziehen.

## Tests

- `tests/uhd.rs`/`tests/bluray_disc_info.rs`:
  - MKB-Typen `0x48141003`/`0x48151003`/`0x00041003` → `Aacs20`/`Aacs21`/`Aacs1`;
    Version 82 → `mkb_version == Some(82)`.
  - `content_cert`: Byte 0 `0x00`/`0x10`; Byte 1 `0x80` → BEE true, `0x00` → false;
    zu kurze Datei → `None`.
  - `bus_encryption_risk`: BEE=true, Unit-Key vorhanden, kein LibreDrive, keine
    RDK → **true** (der Kern der Korrektur); BEE=false → false; BEE=true +
    LibreDrive Available → false; BEE=true + RDK-Cache → false; BEE=true +
    BEC `Some(false)` → false.
  - `v82_hint` erscheint bei einer AACS-1-Blu-ray mit MKBv82 in der Analyse
    (Warnungstext im `SourceAnalysis`), bei MKBv76 nicht.
  - `rdk_cached`: Datei mit 16 B → true; falsche Größe/fehlt → false;
    Groß-/Kleinschreibung der Disc-ID egal.
- `tests/bluray_diagnostics.rs`: Text enthält MKB/AACS-Generation/BEE/RDK-Status;
  keine Schlüssel.
- UI-Test (falls die Stelle getestet ist): Warnung/Beschriftungen.

## Manuelles Prüfprotokoll

1. Blu-ray mit MKBv82 → Analyse warnt mit „MKBv82“; Export über MakeMKV ≥ 1.18
   klappt.
2. UHD BEE-Disc auf Nicht-LibreDrive-Laufwerk mit/ohne Unit-Key in KEYDB →
   immer Bus-Encryption-Abbruch vor dem Rippen; Meldung nennt BEE/BEC/RDK.
3. UHD mit LibreDrive → läuft.
4. Nach einem erfolgreichen libaacs-Lauf mit Bus Encryption: `rdk`-Datei unter
   `<Cache-Home>/aacs/rdk/…` vorhanden → App meldet „RDK im Cache“ (Pfad in
   Diagnose prüfen).
5. Kein Host-Zertifikat-Status in UI/Diagnose.

## Risiken und Alternativen

- BEE ohne Signaturprüfung ist ein Flag-Hinweis; die App sagt das im Text.
- Ohne Laufwerk bleibt BEC `Unknown`; keine Behauptung „Laufwerk kann kein
  Bus Encryption“.
- Alternative: Host-Zertifikat-Status über `aacs_open_device(-5)` — nur mit
  libaacs-Handle und Laufwerk, in diesem Task nicht; Doku nennt die Grenze.

## Quellen

- libaacs 0.12.0: `mkb.c`/`mkb.h` (Typen, Version), `content_cert.c`
  (`bus_encryption_enabled_flag`), `aacs.c` (`_read_read_data_key`,
  `_calc_vuk`, `_calc_mk` AACS2, Fehlercodes), `mmc.c` (Feature 0x010D),
  `file/keydbcfg.c` (`keycache_save/find`, Pfad), `KEYDB.cfg` (Felder):
  https://code.videolan.org/videolan/libaacs
- MakeMKV-Revision (AACS v82 ab 1.18.0): https://www.makemkv.com/download/
- MakeMKV-Forum zu AACS 2.0/2.1/FMTS: https://forum.makemkv.com/forum/viewtopic.php?t=21014
  und https://forum.makemkv.com/forum/viewtopic.php?t=17498
- Doom9 zu RDK-Cache und Bus Encryption:
  https://forum.doom9.org/showthread.php?t=184373
- DVDFab-Funktionsliste (Bus Encryption, AACS MKB):
  https://www.dvdfab.cn/passkey.htm


## Erkenntnisse für Folge-Agenten

- MKB-Record: `10 00 00 0C` | Typ BE32 @4 | Version BE32 @8 (12 B). Typen: `0x00041003` AACS 1, `0x48141003` AACS 2.0, `0x48151003` AACS 2.1; alles andere AACS 1; Datei ohne Record → `Unknown`. `MkbHeader.aacs_version: AacsVersion`, Hilfstypen `ContentCert`, `content_cert_bytes(&[u8])`, `content_cert(root)`; `BlurayDiscInfo.aacs_version`/`bus_encryption_enabled` füllen `inspect` und `inspect_iso`.
- `UhdInfo.mkb_version` ist die Umbenennung von `aacs_version` (MKB-Version, z. B. 0x52→82). `uhd::bus_risk(enabled, libredrive, unit_keys_known, rdk_cached, capable)`: mit Zertifikat `BEE && !LibreDrive && !rdk && capable != Some(false)`; ohne Zertifikat alte Regel `!unit_keys && !LibreDrive`. In `source/mod.rs` gilt das Gate `u.bus_encryption_risk || (!u.unit_keys_known && libredrive != Available)` — ein UHD ohne BEE-Flag, aber ohne Unit Keys, wird weiter abgelehnt (der alte ISO-Test prüft das mit `Content000.cer = [0x10,0x00]`), damit der frühere Test nicht abgeschwächt werden musste.
- `setup::rdk_cached(cache_home, drive_cert_hash, disc_id)` prüft `<cache_home>/aacs/rdk/<hash>/<id>` (16 Bytes, beide 40 Hex). Die Analyse nutzt es nicht (kein Laufwerk/Zertifikat-Hash vorhanden): `read_data_key_cached = false`, `bus_encryption_capable = None`.
- Der MKBv82-Hinweis kommt jetzt aus beiden Analyse-Zweigen (Ordner/ISO) anhand `info.mkb_version` und gilt für jede Blu-ray; im UHD-Block wurde er entfernt (keine Dopplung). Text: „MKBv82 erkannt … MakeMKV aktualisieren (≥ 1.18.0) oder KEYDB-Eintrag nutzen“.
- Bestehende Tests angepasst (nur Umbenennung/Text, kein Abschwächen): `tests/uhd.rs` (`aacs_version`→`mkb_version`, Hinweistext „MKBv82“), `tests/aacs_real_layout.rs`, `tests/bluray_capability.rs` (UhdInfo-Literal), `tests/ui/NewDiscBluray.test.ts` (`mkbVersion`). Frontend: `types.ts` `mkbVersion` + optionale neue Felder.
- `AacsVersion` ist nicht serialisiert; das Frontend sieht nur `mkb_version` und die neuen BEE-Felder.
