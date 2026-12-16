# Task_52 – ISO-Export: entschlüsselten Disc-Baum als UDF-Abbild schreiben

## Ziel

Aus einem bereits entschlüsselten Disc-Baum (`BDMV/`-Ordner oder MakeMKV-Backup
aus Task_48) schreibt Plattenbau ein ISO-Abbild, das Windows/Linux mounten und
Player/ffmpeg lesen können – Menüs, Extras, 3D-SSIF und BD-J bleiben 1:1
erhalten. Der Export ist ein Klon der vorhandenen Dateien, keine neue
Titelerkennung. Kein Brennen, keine Kompression, keine Entschlüsselung neuer
(geschützter) Discs: Quelle ist immer ein fertiger Ordner.

## Hintergrund (Stand 12/2026)

- Task_42 hat einen UDF-2.50-Leser (`core/src/bluray/udf.rs`: AVDP, VDS,
  Partition Maps, FSD, FE/EFE, AD-Typen); `tests/common/udf.rs::UdfBuilder`
  baut Test-Images. Das Gegenstück – ein Schreiber – fehlt.
- MakeMKV-Backup (Task_48) legt die entschlüsselte Struktur in
  `<Serien-/Filmordner>/.plattenbau-backup` ab (`BDMV/`, `CERTIFICATE/`);
  unverschlüsselte Blu-ray-Ordner liegen genauso vor.
- Windows (8+) mountet ISO per Doppelklick, Linux `mount -o loop`, VLC/ffmpeg
  lesen `bluray:` aus einem ISO (der Weg aus Task_42). Blu-ray-Discs nutzen
  UDF 2.50 (ECMA-167 + OSTA UDF 2.50) mit Metadaten-Partition für die
  Dateiverzeichnisse (wie im Leser gelesen).
- Einfachste Form: UDF-only ohne ISO-9660-Bridge (PCs mounten UDF; Blu-ray-
  Player brauchen sie nicht für BDMV). Dateien über 1 GiB brauchen mehrere
  `short_ad`-Extents (je max. 2^30−1 Bytes) oder Long ADs – die AD-Liste muss
  mitwachsen.
- DVD-Video-ISO (`VIDEO_TS`, UDF 1.02 + ISO-9660-Bridge für DVD-Player) ist
  ausdrücklich **nicht** Teil dieses Tasks.

## Abhängigkeiten

- Task_42 (UDF-Leser, `inspect_iso`), Task_45/46 (Marker im ISO),
  Task_48 (Backup-Ordner als typische Quelle).

## Umsetzung (TDD)

1. `core/src/bluray/udf_write.rs` (neu, Gegenstück zu `udf.rs`):
   - Öffentlich: `pub fn write_iso(source: &Path, out_path: &Path, on_progress: &mut dyn FnMut(u64, u64), cancel: &CancelToken) -> Result<IsoSummary, IsoError>`; intern schreibt eine generische Funktion auf `Write + Seek` (Blockgröße 2048), damit Tests ohne große Dateien auskommen.
   - Layout: AVDP @256 (und @N−256, @N wenn Platz), VRS (`BEA01`, `NSR02`/`NSR03`, `TEA01`), VDS (Primary Volume Descriptor, Partition Descriptor, Logical Volume Descriptor, Unallocated Space Descriptor), FSD in der Partition, Root-ICB, Verzeichnis-FIDs, File Entries mit `short_ad`-Chunks (≤ 1 GiB je Extent, logische Größe = Summe) und korrekten Tag-Prüfsummen/CRC; Metadaten-Partition wie im Leser aufbauen.
   - Namen: UDF-`FileIdentifier` als OSTA-komprimierter d-string (Compression ID 1 + Unicode); 8.3-Namen, Leerzeichen, Umlaute, > 64 Zeichen bis 255; `parent`-FID in jedem Verzeichnis, leere Verzeichnisse sind gültig.
   - Zeitstempel (`RecordingDateAndTime`) aus Datei-mtime, ungültige Werte auf einen festen gültigen Wert; Blockgröße/Größenlimit prüfen (Datei > 2^32 Blöcke → deutscher Fehler).
   - IO: erst `<ziel>.part` schreiben, Bytes zählen, `on_progress` etwa alle 64 MiB, `cancel` prüfen; bei Erfolg umbenennen, bei Fehler/Abbruch `.part` löschen. `IsoError` mit deutschen Meldungen (Quelle ungeeignet, Ziel nicht schreibbar, abgebrochen …).
   - Quelle muss `BDMV/` enthalten (sonst Fehler „Keine Blu-ray-Struktur …“); Dateien werden roh kopiert (keine Umwandlung).
2. Anbindung an Ablauf/Queue:
   - `archive::ManifestKind` um `Iso` erweitern (Default bleibt `Title`; alte Manifeste laden weiter); ISO-Einträge zählen nicht als archivierte Folgen, `verify_archive` prüft die Datei wie einen Titel-Eintrag (Größe/blake3).
   - Platzprüfung vor dem Start über `archive::check_space`: Größe = Summe der Quelldateien + ca. 5 %.
   - Tauri-Command `export_iso(source: String, target: String)` async mit `blocking(`, Fortschritt über die vorhandenen Progress-Events, in `tests/tauri_commands.rs` aufnehmen.
3. UI: Bei fertigen Backup-Jobs (Task_48) und bei Blu-ray-Ordner-Jobs ein Knopf „Als ISO sichern“ (Ziel-Dialog, Vorschlag `<Quelle>.iso`), Hinweis „ISO ist nichts für Jellyfin – nur zum Aufheben/Mounten“; Fehler deutsch. `api.ts`/`types.ts` nachziehen, UI-Test.

## Tests

- `tests/udf_write.rs` (neu): kleiner Baum (`BDMV/index.bdmv`, `BDMV/PLAYLIST/00000.mpls`, Datei mit Leerzeichen und Umlaut im Namen, leeres Verzeichnis, `AACS/Unit_Key_RO.inf` + `AACS/MKB_RO.inf`) → ISO schreiben → mit `bluray::udf::UdfImage::open` lesen: Verzeichnisse/Dateien vollständig, Inhalte byte-gleich, `list_dir` korrekt; `bluray::inspect_iso` liefert Disc-ID/MKB/Marker wie beim Ordner; Dateigröße = 2048 × Blockzahl; ISO beginnt mit `BEA01` bei 32768, AVDP bei 256.
- Derselbe Test: AD-Aufteilung einer logisch 2,5 GiB großen Datei über die Splitter-Funktion (ohne die Bytes zu schreiben) → Chunks ≤ 1 GiB, Summe = Dateigröße.
- Fehlerfälle: Quelle ohne `BDMV/` → deutscher Fehler; Ziel nicht schreibbar → Fehler; Abbruch mitten im Schreiben → kein `.part`, kein Ziel; Fortschritt monoton bis 1.
- `tests/queue.rs`/`tests/archive.rs`: ISO-Manifest-Eintrag eigener Art, blockiert keine Folgen, `verify_archive` prüft ihn.
- Manuell (Windows): ISO mounten, mit VLC/ffmpeg `bluray:` Hauptfilm öffnen.

## Manuelles Prüfprotokoll

1. Backup einer Blu-ray (Task_48) → „Als ISO sichern“ → ISO unter Windows per Doppelklick mounten: `BDMV/`, `CERTIFICATE/` vollständig, Hauptfilm im Player abspielbar (ohne Key).
2. Unverschlüsselter Blu-ray-Ordner → ISO → ffmpeg `bluray:` findet die Titel wie beim Ordner.
3. Abbruch mitten im Schreiben: keine `.part`/ISO-Reste, Zielordner unverändert.
4. Zu wenig Platz: klare Zahl vor dem Start.

## Risiken und Alternativen

- Der UDF-Schreiber ist der aufwendigste Teil (Tags, Deskriptor-Ketten, 4-GiB-Grenzen). Alternative „nur ISO-9660“ reicht für BDMV nicht (lange Namen, Verzeichnistiefe) – verworfen.
- Externes mkisofs `-udf` als Abhängigkeit: nicht mitgeliefert, nicht steuerbar – verworfen; reiner Rust-Schreiber, per Round-Trip mit dem eigenen Leser testbar.
- DVD-Video-ISO bleibt offen (ISO-9660-Bridge/UDF 1.02); DVD-Archiv liegt als MKV vor.
- Kein Brennen, kein Image-Mount im Programm.

## Quellen

- ECMA-167 (UDF-Basis): https://ecma-international.org/publications-and-standards/standards/ecma-167/
- OSTA UDF 2.50/2.60: https://www.osta.org/specs/
- Eigener Leser `core/src/bluray/udf.rs`, Test-Builder `tests/common/udf.rs`, Gegenprobe libbluray `disc/udf_fs.c`


## Erkenntnisse für Folge-Agenten

- **udf_write.rs** (1640 Zeilen): `write_iso(source, out_path, on_progress, cancel)` → `IsoSummary{bytes, files}`, `IsoError`; Hybrid ISO-9660+Joliet+Rock Ridge **und** UDF 2.50 (Block 2048). Der Hybrid ist Pflicht, weil libarchive/bsdtar keinen UDF-Leser hat (`strings /usr/lib/libarchive.2.dylib | grep -i udf` leer) — Task-Text „UDF-only“ ist überholt. Layout: ISO PVD/SVD/ISO-Term @16–18, UDF-VRS `BEA01/NSR03/TEA01` @19–21, Main-VDS @23–28 (PVD, IUVD, PD, LVD, USD, Terminator), Reserve-VDS @29–34, LVID+Term @35–36, AVDP @256, dann ISO-Path-Tables + UDF-Partition (FSD, EFE, FID), Trailer 257 Blöcke mit AVDP @N−257 und @N−1.
- **Häufige Fehler, die nur fremde Leser finden** (uns eigener Leser ist tolerant): FIDs müssen lückenlos im Verzeichnisstrom liegen (keine Block-Rundung/Null-Padding – 7-Zip); UDF-2.50-Pflichtfeld IUVD, Domain-ID `*OSTA UDF Compliant` (Rev 0x0250) in LVD/FSD, LVID + Integrity-Sequence-Extent, PD-Inhalt `+NSR03`, AccessType 1/Flags, Charsets/D-Strings in PVD/LVD/FSD, exakte Tag-CRC-Längen, EFE-`ObjectSize`, FE-Permissions `0x7CA5` (sonst 0-Recchte nach Mount); ISO-Metadaten vor der UDF-Partition halten (sonst 7-Zip „data after end of archive“). Deskriptorversion 3 (UDF 2.50).
- **Prüf-Oracles auf macOS** (immer alle drei, eigene Tests genügen nicht): `bsdtar -tvf out.iso` (listet via ISO-9660/RR; Achtung: macOS hdiutil/Joliet normalisiert Namen NFD), `7zz l out.iso` (`Type = Udf`, keine Errors), `hdiutil attach -readonly -nobrowse out.iso` + `cmp` + `hdiutil detach`. Bau dir dafür kurz ein `examples/iso_probe.rs` (Quelle mit BDMV, CERTIFICATE, Umlaut-Datei, leerem Ordner), nach der Prüfung löschen.
- **Grenzen:** Dateien > ~229 GiB → `IsoError::TooLarge` (keine AED-Kette); Namen > 254 Zeichen → Fehler (Compression ID 8 nur für Latin-1, sonst 16/UTF-16BE). Kein DVD-Video-ISO. `extent_chunks(total_len)` purity-frei testbar für > 1 GiB.
- **Einbindung:** `archive::{ManifestKind::Iso, ManifestEntry::describe_iso(iso_path, source_label), check_iso_space(&SystemDiskSpace, source, target)}` (Quellgröße + 5 %), `verify_archive` prüft `Title | Iso` per Hash, `archived_episodes` ignoriert Iso. Tauri: `export_iso(app, state, meta, source, target) -> Result<String,String>` async + `blocking(`, prüft BDMV-Quelle und vorhandenes Ziel, Event `iso-progress { written, total }`, `cancel_iso()` über `AppState::iso_cancel`-Registry (`new_token`/`cancel_slot`); Manifest-Eintrag nur wenn Ziel unter `settings.target_dir`. `src/lib/api.ts`: `exportIso`, `cancelIso`, `onIsoProgress`; `queue.ts`: `isoSource(job)` (fertige Backup-Jobs mit Ziel `.plattenbau-backup`, fertige Blu-ray-Ordner-Jobs; ISO-/Datei-Quelle und laufende Jobs → null), `isoDefaultTarget(source)` (`<Quellordner>.iso` im Elternordner). UI: Knopf in `QueuePage.svelte` über Save-Dialog (`@tauri-apps/plugin-dialog`), Zeile in `QueueView.svelte` mit Progress/Abbrechen/Meldung, Hinweis „ISO ist nichts für Jellyfin“. Test `tests/ui/QueuePageIso.test.ts` (5).
- **Offen:** Windows-Mount des ISO ansehen (Prüfmatrix-Nachtrag Zeilen 24/25); 7-Zip-Tail/Partition-Metadaten-Format auf echten Blu-ray-Playern nicht getestet.
