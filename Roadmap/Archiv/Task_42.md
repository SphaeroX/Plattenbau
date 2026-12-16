# Task_42 – Blu-ray-ISO: Schutzmetadaten aus UDF lesen und vorab prüfen

## Ziel

Ein Blu-ray-ISO-Abbild liefert dieselben Schutzmerkmale wie ein Disc-Ordner:
AACS-Disc-ID, MKB-Version und -Typ, Content-Certificate (Typ, Bus-Encryption-Flag),
BD+-Marker samt SVM-Header, UHD-Marker und `index.bdmv`-Version. Analyse und
Vorabprüfung (liegt ein passender Schlüssel in der KEYDB?) laufen für ISOs
genauso wie für Ordner. Die Warnung „ISO: AACS/BD+ lassen sich erst beim Öffnen
des Images feststellen“ entfällt.

## Hintergrund

- Heute: `SourceKind::BlurayIso` läuft nur über `read_bluray_image`
  (`core/src/source/mod.rs`, Zweig ab dem `if matches!(kind, SourceKind::BlurayIso …)`).
  Dort wird `disc_id = None` gesetzt, `bluray::inspect`/`aacs::prepare`/UHD-Prüfung
  werden übersprungen; es bleiben zwei Warntexte („AACS/BD+ erst beim Öffnen“,
  „nur Playlists ab drei Minuten“). `detect_source` erkennt ISOs über
  `bluray::iso_markers` (Marker-Scan der ersten 64 MiB).
- **BD-ROM ist UDF 2.50** mit 2048-Byte-Sektoren, genau einem Partition
  Descriptor und einer Metadata Partition Map (UDF 2.50 §6.y.4.1). Wurzel,
  File Entries und Verzeichnisdaten liegen in der virtuellen Metadata-Partition
  (Partition-Map-Index 1), Datei-Extents in der physischen Partition (Index 0).
  Wer die Metadata-Map ignoriert, findet trotz gültigem AVDP/VDS kein
  Wurzelverzeichnis.
- Pfad durch das Image:
  AVDP (LBA 256; Backups N−256, N) → VDS (PVD, Partition Descriptor, LVD,
  Terminator; höchste `seq_num` mit vollständigem Satz) → Partition Maps
  (Type 1; Type 2 mit Identifier „*UDF Metadata Partition“, `metadata_file_location`
  @40) → Metadata File (EFE mit FileType 250) → FSD (rootdir_icb als long_ad @400)
  → File Entry/Extended File Entry → File Identifier Descriptor → Extent.
- Wichtige Feldlagen (alle belegt, siehe Quellen):
  - Deskriptor-Tag 16 B: ID@0 u16, Checksumme@4 (Summe aller Tag-Bytes außer
    Byte 4, mod 256), CRC@8 (CRC-16/CCITT 0x1021, Init 0, über
    `bytes[16..16+crc_len]`, `crc_len==0` = kein CRC), `tag_loc`@12.
  - Partition Descriptor (Tag 5): `partition_number`@22, `start_block`@188,
    `num_blocks`@192. LVD (Tag 6): `block_size`@212 (muss 2048 sein),
    Partition-Maps @440 (`num_partition_maps`@268, Tabellenlänge@264).
  - Partition-Map: `type` u8@0, `length` u8@1. Type 1: `partition_ref`@4.
    Type 2 (64 B): EntityID ab @4, `partition_number`@38,
    `metadataFileLocation`@40, `metadataMirrorFileLocation`@44.
    **`partition_ref` in long_ad/short_ad ist der Index der Partition Map, nicht
    die `partition_number` des PD.**
  - FSD (Tag 256): `rootdir_icb` long_ad @400. FE (Tag 261): `information_length`@56,
    `l_ea`@168, `l_ad`@172, Daten ab 176+`l_ea`. EFE (Tag 266):
    `information_length`@56, `l_ea`@208, `l_ad`@212, Daten ab 216+`l_ea`.
    ICB-Tag ab @16, `strategy_type` u16@20 (muss 4 sein), `file_type`@27
    (4 Verzeichnis, 5 Datei, 250/251 Metadata main/mirror), `flags` u16@34.
  - `flags & 7` = Allocation-Descriptor-Typ: 0 short_ad (8 B:
    `len|type`@0, `lba`@4), 1 long_ad (16 B: `len|type`@0, `lba`@4,
    `partition_ref`@8), 2 extended_ad (20 B), 3 embedded (Daten stehen im
    ICB, Länge `l_ad`, echte Länge `information_length`). Länge in den
    unteren 30 Bit (max. 1 073 741 823 B je AD); obere 2 Bit = Extent-Typ
    (0 belegt, 1/2 ungeschrieben, 3 → Allocation Extent Descriptor Tag 258 mit
    weiteren ADs ab Offset 24). Dateien > 4 GB brauchen mehrere Extents/Ketten.
  - FID (Tag 257): `file_char`@18 (`0x04` gelöscht, `0x08` parent überspringen),
    `l_fi`@19, `icb` long_ad@20, `l_iu` u16@36, Daten ab 38, Länge
    `(38+l_iu+l_fi+3) & ~3`. Name nicht NUL-terminiert; Byte 0 =
    Compression ID (8 = Latin-1, 16 = UTF-16BE).
  - Endianness: UDF durchgehend little-endian; AACS-Dateien und BDMV big-endian.
- Zu lesende Dateien (im ISO unter denselben Pfaden wie im Ordner):
  - `AACS/Unit_Key_RO.inf` – Disc-ID = SHA-1 über die **ganze** Datei inkl.
    Padding (nicht nur bis `Unit_Key_Block_start_address`). Fallback
    `AACS/DUPLICATE/Unit_Key_RO.inf`.
  - `AACS/MKB_RO.inf` – Record-Folge, Record 0 = `10 00 00 0C` mit MKB-Typ
    @4 (BE32; `0x48141003`/`0x48151003` = AACS 2.0/2.1, sonst AACS 1) und
    Version @8 (BE32; „MKBv82“ = 82, nicht AACS-Spezifikationsversion).
  - `AACS/Content000.cer` – Byte 0: `0x00` AACS 1, `0x10` AACS 2;
    Byte 1 Bit 7 = Bus-Encryption-Enabled-Flag (BEE).
  - `BDSVM/00000.svm` – BD+-Marker (libbluray/libbdplus prüfen genau diese
    Datei); Header: „BDSVM_CC“@0, Jahr BE16@0x0d, Monat@0x0f, Tag@0x10.
  - `BDMV/index.bdmv` – „INDX“@0 + ASCII-Version @4 („0200“ BD, „0300“ UHD).
  - `disc.inf` im Wurzelverzeichnis (Hinweis eines Hintergrund-Entschlüsselers).
- **Keine neue Laufzeit-Crate.** Geprüfte Kandidaten (Stand 12/2026):
  `hadris-udf` 3.0.0-rc.4 (MIT, Release-Kandidat, 2.50-Abdeckung unklar),
  `atlas-udf` 26.1.1-a (MPL-2.0, Pre-Alpha), `bdinfo-rs-core` (LGPL, Teilmengen),
  `libmkiso` 0.1.5 (MIT, nur als Dev-Werkzeug brauchbar). Eigenbau 600–900 LOC
  plus Test-Builder ist der tragfähige Weg; `sha1` 0.10 ist bereits Dependency.
- Die bestehenden ISO-Warnungen und -Tests (`tests/bluray_iso.rs`) bleiben gültig,
  soweit sie Playlist-Listing und ffprobe-Fake betreffen.

## Abhängigkeiten

- keine (nutzt vorhandene `sha1`, `bluray::disc_id`, `bluray::mkb_header`,
  `bluray::content_cert_generation`, `bluray::iso_markers`).
- Task_44 (BD+-Generation/-Datum) und Task_46 (BEE/MKBv82) bauen auf dem
  `BlurayDiscInfo` auf, das hier auch für ISOs gefüllt wird.

## Umsetzung (TDD)

1. Neues Modul `core/src/bluray/udf.rs` (bei Bedarf Untermodul `udf/tag.rs`):
   - `pub struct UdfImage { … }` mit `pub fn open(path: &Path) -> Result<UdfImage, UdfError>`
     und `pub fn open_bytes(bytes: &[u8]) -> Result<UdfImage, UdfError>` (für Tests).
   - Lese-API: `pub fn read_file(&self, path: &[&str]) -> Result<Option<Vec<u8>>, UdfError>`
     und eine begrenzte Variante `read_file_limited(path, max_bytes)` (z. B. 64 MiB).
   - Intern: `ReadAt`-Trait (Datei + Slice) → `read_sector(lba)`, Tag-Prüfung
     (Checksumme, CRC, Version 2/3), `parse_vds`, `parse_partition_maps`
     (Type 1 + Metadata Type 2, unbekannte Typen überspringen), `metadata`-Mapping
     (Metadata-File-EFE → virtuelle Blocknummer → physischer LBA; alle Short_ADs,
     nicht nur den ersten), `file_entry` (FE + EFE), `allocation_extents`
     (AD-Typen 0/1/2/3, Typ-3-Ketten mit Zyklus- und Tiefenlimit),
     `dir_entries` (FID-Kette mit Längenprüfung), `path lookup`.
   - Alle Pufferlängen aus dem Image gegen Datei-/Imagegröße prüfen, Allokationen
     auf ein Maximum begrenzen, keine Panics (`Result`, kein `unwrap`).
   - Blockgröße != 2048 oder fehlender AVDP → `UdfError::NotUdf` (der Aufrufer
     fällt auf den alten ISO-Weg mit Warnung zurück). Images mit Prefix/Session:
     AVDP-Kandidat über gültige Tag-Location 256 suchen, sonst ablehnen.
2. `core/src/bluray/mod.rs`:
   - `pub fn inspect_iso(path: &Path) -> Option<BlurayDiscInfo>` (Name offen,
     solange `inspect(root)` bleibt): öffnet das Image und füllt dieselben Felder
     (aacs, bdplus, mkb_version, disc_id, has_disc_inf, zusätzlich später
     bdplus_generation/date und `index_version` aus Task_44).
   - `pub fn inspect_disc(kind: &SourceKind)`-artige Hilfsfunktion vermeiden,
     damit `bluray` nicht von `source` abhängt; stattdessen `inspect_iso`.
   - `BlurayDiscInfo` bleibt `PartialEq + Eq`; neue Felder nur mit Default-fähigen
     Option-Werten.
3. `core/src/bluray/aacs.rs`: `prepare` aufteilen in
   `prepare_from_info(info: &BlurayDiscInfo, keydb_path: Option<&Path>)` (rein,
   testbar, nimmt `disc_id` und `aacs`-Flag) und `prepare` (Ordner, ruft
   `inspect(root)` + `prepare_from_info`). `DiscKeyState` unverändert.
4. `core/src/source/mod.rs`:
   - Im `BlurayIso`-Zweig: zuerst `bluray::inspect_iso(path)`; bei Erfolg
     `disc_id`, `mkb_version`, AACS-/BD+/`disc.inf`-Warnungen und
     `aacs::prepare_from_info` genau wie im Ordner-Zweig; `BlurayProtected`/
     `MissingKey`-Pfad (inkl. `disc_id` in der Fehlermeldung) nutzen.
   - UHD-Prüfung für ISOs: `uhd::is_uhd` braucht eine Ordner-/Datei-Abstraktion.
     Einfachster Weg: `uhd::inspect_from_info(info: &BlurayDiscInfo, keydb_path)`
     für die Marker (`AacsGeneration`, `Unit_Key_RO.inf`-Größe) ergänzen; Bus-
     Encryption-Gate wie im Ordner-Zweig. (LibreDrive ist bei ISO ohne Laufwerk
     nicht verfügbar; das Feld bleibt `Unknown`.)
   - Fallen `inspect_iso` oder `prepare_from_info` aus (kein UDF), bleibt der
     bisherige Weg mit Warnung „ISO: Schutzmerkmale nicht lesbar – …“.
   - Die Warnung „AACS/BD+ lassen sich erst beim Öffnen des Images feststellen“
     entfällt nur, wenn der UDF-Leser gegriffen hat.
   - `read_bluray_image` (FFmpeg-Listing ≥ 3 min, keine Kapitel/Sprachen) bleibt;
     die zweite Warnung bleibt.
5. `core/src/bluray/diagnostics.rs`: ISO-Fälle im Bericht kennzeichnen
   (`disc_id`, MKB, BD+ wie Ordner) — bestehende `DiscInfo`-Felder nutzen.
6. Doku: `docs/bluray.md` Abschnitt „Abbilder (ISO)“ neu schreiben (was jetzt
   geht, was nicht: Kapitel/Sprachen nur beim Ordner, Playlists weiter über
   FFmpeg-Listing, UHD-ISO ohne Bus-Encryption-RDK wie bisher),
   `docs/architecture.md` Modul-Liste um `bluray::udf` ergänzen.

## Tests

- `tests/common/udf.rs` (neu): UDF-2.50-Builder für Fixtures — AVDP, VDS
  (PVD/PD/LVD/Terminator), Partition Maps (Type 1 + Metadata Type 2),
  Metadata-File-EFE, FSD, Verzeichnis-FE/FID, Datei-FE mit short_ad, long_ad,
  embedded und Typ-3-Kette; Tag-Checksumme und CRC korrekt berechnen.
- `tests/bluray_udf.rs` (neu):
  - Mini-Image mit `AACS/Unit_Key_RO.inf`, bekanntem Inhalt → `inspect_iso`
    liefert die erwartete SHA-1-Disc-ID (unabhängig berechnen, nicht aus dem
    Code zurückgeben).
  - `MKB_RO.inf` mit Typ `0x00041003` v82 → `mkb_version == Some(82)`,
    `generation == Aacs1`; Typ `0x48141003` → `Aacs2`.
  - `Content000.cer` Byte 0 `0x00`/`0x10` → Generation; BEE-Bit wird in Task_46
    ausgewertet (hier nur Datei vorhanden).
  - `BDSVM/00000.svm` → `bdplus == true`, (Task_44: Generation/Datum).
  - `BDMV/index.bdmv` „INDX0200“/„INDX0300“.
  - Fehlende Dateien → `None`, kein Fehler; `AACS/DUPLICATE`-Fallback;
    Datei in mehreren Extents; eingebettete Datei (embedded); 0-Byte-Datei;
    abgeschnittenes Image → `Err`/`None` ohne Panic; falsche Blockgröße;
    unbekannte Partition-Map; kaputte Tag-Checksumme → Datei fehlt.
  - Große Datei-Simulation: `information_length` > Summe der AD-Längen wird
    auf die Summe gekürzt; AD-Länge 0 wird übersprungen; Zyklus in Typ-3-Kette
    endet mit Fehler.
- `tests/bluray_iso.rs`: bestehende Fälle unverändert grün lassen; ergänzen:
  ISO-Fixture mit UDF-Metadaten und Fake-FFmpeg → `disc_id` gesetzt,
  Key-Missing-Warnung wie beim Ordner, der alte Text kommt nicht mehr; ISO
  ohne erkennbares UDF → alter Text bleibt.
- `tests/bluray_disc_info.rs`: `inspect_iso` mit vollem/schütterem Baum.

## Manuelles Prüfprotokoll

1. ISO einer AACS-Blu-ray (Ordner vorher entpackt): `sha1sum AACS/Unit_Key_RO.inf`
   mit `disc_id` in Plattenbau vergleichen.
2. ISO mit VUK in KEYDB → Analyse und Export; ISO ohne VUK → `MissingKey` mit
   Disc-ID und Hinweis auf KEYDB-Update (statt „erst beim Öffnen“).
3. UHD-ISO ohne Bus-Encryption-Risiko/Unit Key → Verhalten wie Ordner-UHD.

## Risiken und Alternativen

- UDF 2.60/UHD-Metadaten sind nicht separat belegt; unbekannte Deskriptoren
  und Map-Typen überspringen, keine harten Versionsprüfungen außer Blockgröße.
- Kein Schreiben, keine Symlinks, kein VAT (bei BD ausgeschlossen).
- Alternative: `hadris-udf` als Dependency — verworfen, weil Release-Kandidat
  und die 2.50-Metadaten-Partition nicht gesichert dokumentiert ist.
- Der Parser ist untrusted-input-Kritisch: Längenlimits, Kettenlimits,
  Speicherobergrenzen (z. B. 64 MiB je Datei, 512 MiB gesamt) sind Pflicht.

## Quellen

- ECMA TR/112-3 (UDF 2.50) und ECMA TR/112-2 (UDF 2.60):
  https://ecma-international.org/wp-content/uploads/ECMA_TR-112-3_1st_edition_december_2023.pdf
- ECMA-167 (Volume and File Structure):
  https://dev.ecma-international.org/wp-content/uploads/ECMA-167_2nd_edition_december_1994.pdf
- libudfread (Referenzimplementierung, Tag/CRC/FE/EFE/AD/FID/Metadata-Mapping):
  https://code.videolan.org/videolan/libudfread/-/blob/master/src/ecma167.c
  und https://code.videolan.org/videolan/libudfread/-/blob/master/src/udf_volume.c
- AACS Blu-ray Disc Pre-recorded Book Rev. 0.921 (Tab. 2-1 Content Certificate,
  §3.9.3 Unit Key File): https://aacsla.com/wp-content/uploads/2019/02/AACS_Spec_BD_Prerecorded.921.pdf
- libaacs: `crypto.c` (Disc-ID = SHA-1 über Unit_Key_RO.inf), `mkb.c`/`mkb.h`
  (Record-Framing, MKB-Typen), `content_cert.c` (Byte 0/1), `unit_key.c`
  (AACS2-64-Byte-Sätze): https://code.videolan.org/videolan/libaacs
- libbluray: `aacs.c`, `bdplus.c`, `bdmv_parse.c`, `index_parse.c`:
  https://code.videolan.org/videolan/libbluray
- libbdplus `bdplus.c` (lädt `BDSVM/00000.svm`):
  https://code.videolan.org/videolan/libbdplus
- Crates geprüft: https://crates.io/crates/hadris-udf ,
  https://crates.io/crates/atlas-udf , https://crates.io/crates/bdinfo-rs-core ,
  https://crates.io/crates/libmkiso


## Erkenntnisse für Folge-Agenten

- Neues Modul `bluray::udf` (nur lesen, 2048-B-Blöcke): AVDP@256 → VDS (PVD/PD/LVD/Terminator) → Partition Maps (Type 1 und Type 2 „*UDF Metadata Partition“) → Metadata File (EFE mit Short_ADs) → FSD → FE (261)/EFE (266) → FID. AD-Typen short/long/extended/embedded, Typ-3-Kette (Tag 258), OSTA-Namen (Compression ID 8/16); unbekannte Maps/Deskriptoren werden übersprungen, Blockgröße ≠ 2048 → `Malformed`, fehlender AVDP → `NotUdf`.
- Der Parser prüft Checksumme + CRC des Deskriptor-Tags, nicht `tag_loc`. FIDs werden nur auf ID 257/0 geprüft (kein CRC). `read_file` liefert `Ok(None)` für fehlende Dateien **und** für ungültige FE-Tags; strukturelle Fehler (VDS, Metadata File, FSD) sind `Err`.
- `inspect_iso(path)` füllt `BlurayDiscInfo` wie `inspect(root)`: BDMV-Verzeichnis nichtleer, Unit-Key (primär, sonst `AACS/DUPLICATE`), Disc-ID = SHA-1 über die ganze Datei, MKB-Kopf, `BDSVM/*.svm`, `disc.inf`. `aacs` heißt „Datei vorhanden“: ein genulltes `Unit_Key_RO.inf` ergibt `aacs=true` und `disc_id=Some(sha1(zeros))` (nicht die Konstante `UNENCRYPTED_DISC_ID`, die Hashes hängen von der Dateilänge ab). Deshalb prüft `aacs::prepare_for_id(disc_id, unit_all_zero, …)` zusätzlich die Null-Lage.
- `aacs`: `prepare_with`/`prepare` nutzen jetzt `prepare_for_id`; neu `prepare_iso(image, disc_id, ffmpeg, keydb_override)` (liest das Unit-Key-File selbst für die Null-Prüfung) und `prepare_for_id(…, appdata, programdata)` für Tests mit expliziten Pfaden.
- `bdplus::state_known(has_bdplus, dir, dll)` für ISOs; `state(root, …)` ruft es. `uhd::is_uhd` nutzt jetzt `uhd_by_markers(…)`; neu `uhd::inspect_iso_with`/`inspect_iso_resolved` (liest MKB, Content-Cert und Unit-Key aus dem UDF-Baum).
- ISO-Zweig in `source/mod.rs`: MKB-Version, Disc-ID, AACS-/BD+-Warnungen, Key-Preflight (`needs_key`), BD+-Risikopfad (`allow_bdplus_risk`), UHD-Gate (`BusEncryption`) und die Warnung „Schutzmerkmale nicht lesbar“ (alter Weg). Ein `BlurayProtected` aus `read_bluray_image` bekommt die Disc-ID aus dem Preflight mitgegeben.
- Testhelfer `tests/common/udf.rs` baut UDF-2.50-Abbilder (PD0 Daten, PD1 Metadaten mit Metadata File; `AdMode::{Long,Short,Embedded,ShortChain}`, `.with_old_fe`, `.corrupt_tag`, `.block_size`, `.with_unknown_map`). Tests: `tests/bluray_udf.rs` (Parser, `inspect_iso`), `tests/bluray_iso_udf.rs` (Analyse).
- Keine neue Abhängigkeit. Auf macOS `APPDATA=/tmp/pbapp` setzen, sonst schlägt `bluray_source::equal_playlists…` fehl (Default-Overrides-Pfad braucht APPDATA); FFmpeg-/DLL-/`cmd`-Tests scheitern dort umgebungsbedingt.
