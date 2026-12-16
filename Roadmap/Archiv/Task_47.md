# Task_47 – 3D-Blu-ray erkennen und als Basis-View kennzeichnen

## Ziel

Plattenbau erkennt 3D-Blu-rays (MVC) und sagt es dem Nutzer klar: archiviert
wird derzeit nur die Basis-View (2D, linkes Auge). Die Analyse kennzeichnet
solche Titel/Discs, die Warnung nennt den MakeMKV-Weg für den Erhalt des
3D-Tracks. Es wird nie mehr 3D versprochen, als der FFmpeg-Sidecar leisten kann.

## Hintergrund (Stand 12/2026, Quellen geprüft)

- **Technik:** Blu-ray 3D speichert H.264/MVC (Annex H, Stereo High). Die
  Basis-View ist normales AVC; die Dependent-View besteht aus MVC-Slices, die
  ohne Basis-View nicht dekodierbar sind. 3D-Playlists verweisen über einen
  Sub-Path vom **Typ 8** („SS Video“) auf die zweite View; unter
  `BDMV/STREAM/SSIF/` liegen `.ssif`-Dateien mit beiden verschränkten Views,
  daneben existieren die einzelnen `.m2ts`-Clips.
- **FFmpeg 9.1 (Sidecar) kann kein MVC:** kein MVC-Decoder; der 18-teilige
  Patch von Dom Cobley (25.08.2026, ffmpeg-devel) ist bis Master 15.12.2026
  nicht gemergt. `bluray:` liefert bei 3D-Titeln still die Basis-View;
  libbluray 1.5.2 kennt 3D nur als Metadatum und nutzt SSIF nicht. Ein
  eigener MVC-Decoder (`altc264`, MIT, 0.1.1, 10/2026) ist sehr jung und
  SSIF-Demuxing wäre Eigenarbeit — **nicht Teil dieser Aufgabe** (optionaler
  Spike, siehe unten).
- **MakeMKV** führt bei 3D-Discs zwei Videospuren (Basis-View + „Mpeg4 MVC“);
  der MakeMKV-Weg kann den 3D-Track erhalten (Backend existiert, Task_29).
- **Erkennung (drei Signale):**
  1. `BDMV/STREAM/SSIF` existiert (billigste Heuristik; kann bei kaputten
     Backups als `.ssif.smap` statt `.ssif` vorliegen — Verzeichnis zählt).
  2. MPLS-Sub-Path mit `type == 8`. Aufbau in libbluray `mpls_parse.c`:
     u32 Länge, u8 reserviert, u8 Typ, 15 Bit reserviert + 1 Bit `is_repeat`,
     u8 reserviert, u8 `sub_playitem_count`, dann Sub-PlayItems, danach Sprung
     an `pos + len`. Plattenbau (`core/src/bluray/mpls.rs::parse_mpls`) liest
     bisher nur die Anzahl der Subpaths (`c.skip(2); // sub paths`) und
     überspringt sie.
  3. `BDMV/index.bdmv`: Header 12 B („INDX“@0, Version @4, `IndexesStartAddress`
     @8, `ExtensionDataStartAddress` @12). AppInfo beginnt bei **Byte 40**:
     u32 Länge (34), dann ein Byte mit `initial_output_mode_preference` (Bit 6,
     0 = 2D, 1 = 3D) und `content_exist_flag` (Bit 5, 3D-Inhalt vorhanden),
     danach 4 Bit `initial_dynamic_range_type`, 4 Bit `video_format`, 4 Bit
     `frame_rate`, 32 B `user_data`. libbluray exponiert beides als
     `disc_info.content_exist_3D` / `initial_output_mode_preference`.
     Plattenbau liest `index.bdmv` heute nicht (nur `is_bluray_folder` prüft
     Existenz).
- **Heutiger Stand:** `bluray::mpls::Mpls` hat kein Subpath-Modell; es gibt
  keinen 3D-Hinweis in `SourceAnalysis` oder der UI; `docs/bluray.md` nennt
  3D nicht.

## Abhängigkeiten

- keine für die Erkennung (Task_29 MakeMKV-Backend existiert bereits).
- Task_48 (`backup --decrypt`) ist der Ausweg für vollständige 3D-Sicherungen.

## Umsetzung (TDD)

1. `core/src/bluray/mpls.rs`:
   - Subpaths parsen: `pub struct SubPath { pub kind: u8, pub is_repeat: bool, pub sub_play_item_count: u8 }`,
     `Mpls` um `pub sub_paths: Vec<SubPath>` erweitern. Nach den PlayItems
     (Position, an der bisher gesprungen wird) `sub_count` Subpaths nach dem
     obigen Layout lesen; Länge begrenzen/prüfen, bei Fehler bleibt der Rest
     `sub_paths` leer (tolerant wie der bestehende Parser, siehe Doku-Kommentar
     „Eine beschädigte STN-Tabelle kostet nur die vorläufige Spurliste“).
   - `pub fn is_3d(&self) -> bool` → `sub_paths.iter().any(|s| s.kind == 8)`;
     `Mpls` bleibt `Clone`, Tests/Initialisierer anpassen.
2. `core/src/bluray/mod.rs` (oder `bluray/index.rs`):
   - `pub struct IndexInfo { pub version: String, pub content_exists_3d: bool, pub initial_output_mode: Option<bool> }`
   - `pub fn index_info(root: &Path) -> Option<IndexInfo>`: Datei lesen,
     mindestens 48 B; „INDX“ + Version-String (4 ASCII) prüfen; AppInfo bei
     Byte 40: u32 Länge ≥ 34 akzeptieren (wie libbluray nur loggen), Bits aus
     dem Byte bei 44 lesen. `None` bei zu kurzer Datei/unbekanntem Format.
   - `BlurayDiscInfo` um `pub is_3d: bool` erweitern (aus SSIF-Verzeichnis
     ODER `index_info.content_exists_3d`; MPLS-Signal kommt aus den Titeln).
3. `core/src/source/mod.rs`:
   - Titel: `Title.is_3d`? Nein — 3D ist Disc-Eigenschaft; die MPLS-Erkennung
     ist pro Titelpraktisch gleich. Entweder `SourceAnalysis`-Feld
     `three_d: bool` (aus `BlurayDiscInfo.is_3d` ODER irgendein Titel mit
     `mpls.is_3d()`) und eine Warnung: „3D-Blu-ray (MVC) erkannt: archiviert
     wird nur die Basis-View (2D). Für den 3D-Track das MakeMKV-Backend nutzen
     (erzeugt zwei Videospuren).“ Alternative: pro `Title` flaggen und die
     Warnung einmal setzen. Keine Auswahloption „3D“ vortäuschen.
   - Bei ISO: über Task_42 (`SSIF`/`index.bdmv` im UDF) bzw. sobald Titel
     geparst sind über MPLS; Warnung gleich.
   - Beim MakeMKV-Backend: Hinweis, dass der 3D-Track nur so erhalten bleibt;
     keine extra Profilwahl in dieser Aufgabe.
4. UI/Diagnose: 3D-Kennzeichnung in der Analyse (Chip „3D“ o. ä. wo die
   Format-Badges sitzen) und im Diagnosebericht (`DiscInfo` + Text). `types.ts`
   nachziehen; Texte deutsch.
5. Doku: `docs/bluray.md` um 3D/MVC-Abschnitt ergänzen (was geht: Erkennung +
   Hinweis, MakeMKV-Erhalt; was nicht: FFmpeg-Dekodierung, SBS-Konvertierung,
   SSIF-Demuxing; altc264-Spike als Option nennen); `Roadmap/README.md`
   Auffälligkeiten.

## Tests

- `tests/bluray_mpls.rs`: Fixture mit Subpath Typ 8 → `is_3d()`; Subpath
  Typ 1/2/5 → false; kaputte Subpath-Länge → keine Panik, `sub_paths` leer;
  bestehende MPLS-Fixtures unverändert grün (`tests/common/mod.rs::mpls_bytes`,
  `mpls_blob` unverändert).
- `tests/bluray_disc_info.rs`: `index_info` mit synthetischem `index.bdmv`
  („INDX0200“, AppInfo Länge 34, Bits: 3D-Flag gesetzt/nicht gesetzt);
  `is_3d` aus SSIF-Verzeichnis, aus Index-Flag, aus MPLS-Titel; kein false
  positive bei normaler BD.
- `tests/bluray_source.rs`/`tests/bluray_iso.rs`: Warnung erscheint genau
  einmal, wenn 3D erkannt; nicht bei unverschlüsselter 2D-BD.
- UI-Test, falls die Analyse-Badges getestet sind.

## Manuelles Prüfprotokoll

1. 3D-Blu-ray (z. B. „Gravity 3D“): Analyse warnt/kennzeichnet „3D“; Export mit
   Standardweg liefert 2D-Basis-View (Bild gegen Player vergleichen, keine
   Doppelbilder).
2. 2D-Disc derselben Edition (getrennte Disc) → kein Hinweis.
3. MakeMKV-Backend auf 3D-Disc: zwei Videospuren (AVC + MVC) in der Ausgabe
   (MakeMKV-Log), Hinweis der App passt.

## Risiken und Alternativen

- SSIF-Verzeichnis ist Heuristik; verlassen wird sich auf Index-Flag und
  MPLS-Subpath. Falsche „3D“-Warnung ist harmlos, verschwiegenes 3D nicht.
- MVC→SBS (`altc264`, SSIF-Demux, `bdtools` als Referenz) wäre ein eigenes
  Projekt; erst nach belastbarem Nachweis auf echten Discs und nur als
  ausdrücklich optionales Feature.
- `.ssif.smap`-Backups: für Erkennung reicht das Verzeichnis, fürs Demuxen
  nicht — hier kein Demux.

## Quellen

- FFmpeg-MVC-Patch (nicht gemergt): https://www.mail-archive.com/ffmpeg-devel@ffmpeg.org/msg190344.html
- FFmpeg `libavformat/bluray.c`, libbluray Issue #44 (3D/SSIF nicht genutzt):
  https://code.videolan.org/videolan/libbluray/-/issues/44
- libbluray `bdnav/mpls_data.h` (`mpls_sub_path_ss_video = 8`),
  `bdnav/mpls_parse.c` (`_parse_subpath`), `bdnav/index_parse.c`
  (`_parse_app_info`: Byte 40, Bit-Layout), `bluray.h`:
  https://code.videolan.org/videolan/libbluray
- MakeMKV-FAQ/Forum zu 3D-Tracks („Mpeg4 AVC“ + „Mpeg4 MVC“):
  https://www.makemkv.com/faq/
- `altc264` (Rust, MIT): https://github.com/ALT-C-TECHNOLOGY/altc264 ,
  `bdtools` (SSIF→SBS-Referenz): https://github.com/brunoga/bdtools


## Erkenntnisse für Folge-Agenten

- MPLS-Playlist-Kopf: `u32 len | u16 reserved | u16 n_playitems | u16 n_subpaths`; die Subpath-Anzahl ist das u16 hinter den Playitems (nicht ein u8 im Subpath-Block). Subpath-Record: `u32 len` (ab Record-Start), `u8 reserved`, `u8 type`, `u16 flags` (Bit 0 = is_repeat; wir lesen das LSB), `u8 reserved`, `u8 sub_playitem_count`, danach Sub-Playitems. `parse_sub_paths(c, count)` ist tolerant (max. 32), `Mpls.sub_paths`/`is_3d()`; `SubPath` ist serialisiert (camelCase) und hat nur `kind`, `isRepeat`, `subPlayItemCount`.
- `bluray::index_info_bytes(&[u8])`: „INDX“ + 4 ASCII Version, AppInfo-Länge u32 @40 ≥ 34, Flags @44: Bit 5 (0x20) = 3D-Inhalt, Bit 6 (0x40) = 3D bevorzugt. `index_info(root)` liest `BDMV/index.bdmv`; `SSIF_DIR`/`INDEX_FILE` Konstanten. `inspect` prüft SSIF-Verzeichnis ODER Index-Flag ODER irgendein MPLS mit Typ 8; `inspect_iso` zusätzlich über `list_dir("BDMV/STREAM/SSIF")` (nicht leer) und Playlist-Dateien (max. 64, je ≤ 512 KiB).
- Warnung genau einmal (`THREE_D_WARNING` in `source/mod.rs`, beide Zweige nach dem MKBv82-Hinweis anhand `three_d`); `SourceAnalysis.three_d`; `diagnostics::DiscInfo.three_d` → Text „3D: ja“. Frontend `threeD` in `types.ts`, Chip „3D“ mit title „MVC: archiviert wird nur die Basis-View (2D)“ in `NewDisc.svelte`.
- Testhelfer `common::mpls_bytes_with_subpaths(items, marks, kinds)` schreibt Subpath-Köpfe (Länge 10, 0 Sub-Playitems); `mpls_bytes` ruft ihn mit leerer Liste. ISO-Test: `UdfBuilder::write(&scratch, "disc.iso")` (Builder per `&`/Methoden-Chaining auf `&UdfBuilder::new()`).
- UI-Tests: `screen.findByText("3D")` reicht als Chip-Nachweis, `title` prüfen.
