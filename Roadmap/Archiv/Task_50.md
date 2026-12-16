# Task_50 – DVD-VR (CPRM-Aufnahmen) erkennen und verständlich abweisen

## Ziel

DVD-VR-Discs (`DVD_RTAV/VR_MANGR.IFO`) werden als solche erkannt und sofort
mit einer klaren, ehrlichen deutschen Meldung abgewiesen statt als
„nicht unterstützte Quelle“ zu enden. Es wird **keine** halbe Rohsicherung als
„Titel“ ausgegeben und kein Löschen/Überschreiben von etwas versprochen.
Echte DVD-VR-Unterstützung ist ausdrücklich ein eigenes, später zu
entscheidendes Vorhaben.

## Hintergrund (geprüft 12/2026)

- **DVD-VR** ist das Aufnahmeformat für DVD-R/-RW/-RAM: Wurzel `DVD_RTAV/` mit
  `VR_MANGR.IFO` (+ `.BUP`) und meist einem einzigen `VR_MOVIE.VRO`
  (MPEG-Programmstrom mit VOBUs/RDI-Packs, alle Aufnahmen hintereinander),
  optional `VR_STILL.VRO`/`VR_AUDIO.VRO`; UDF 2.0. Titel, Playlisten und
  Schnitte stehen in PGIT/PG_GI/PS_GI, User-Defined Cells und Time Maps der
  IFO; gelöschte Bereiche bleiben physisch im VRO.
- **Keine öffentliche Spezifikation** (pixelbeat: ca. 5000 € + NDA). libdvdread
  7.1.0 (Juli 2026) parst VR-IFOs (neue APIs `DVDOpenVideoRecording`), libdvdcss
  1.6.0 (Juli 2026) entschlüsselt CPRM — aber CPRM braucht Laufwerks-SCSI
  (AGID/Bus-Key, Media ID, MKB); aus einem ISO/Image ist CPRM **nicht**
  entschlüsselbar. libdvdread/libdvdcss sind GPL-2: statische Einbindung in den
  MIT-Core scheidet aus; der bisherige Weg ist eine zur Laufzeit geladene DLL
  (wie `libdvdcss-2.dll`), Lizenzfrage im Projekt klären.
- **FFmpeg 9.1** hat keinen DVD-VR-Demuxer; `dvdvideo` ist DVD-Video
  (`libdvdnav`, `ifoOpen(0)`). `ffmpeg -f mpeg -i VR_MOVIE.VRO` liest rohen PS,
  kennt aber keine Titel/Schnitte und liefert gelöschte Bereiche mit; bei CPRM
  kommt Müll heraus. HandBrake-Problemberichte passen dazu (nicht abschließend
  geklärt).
- **Heute:** `detect_source` prüft `VIDEO_TS`/`BDMV`/ISO/Medien; `DVD_RTAV`
  fällt in `SourceError::Unsupported`. Kein `DVD_RTAV` im Code.
- Testbarkeit ist schlecht: es gibt keine frei erzeugbaren/verfügbaren
  VR-IFO+VRO-Fixtures (kein ffmpeg-Muxer, keine FATE-Samples, keine
  libdvdread-Testdaten gefunden). Deshalb bleibt diese Aufgabe bewusst bei
  Erkennung + Meldung.

## Abhängigkeiten

- keine.

## Umsetzung (TDD)

1. `core/src/source/mod.rs`:
   - `detect_source`: Ordner mit `DVD_RTAV/VR_MANGR.IFO` (case-insensitiv für
     Dateinamen, wie die anderen Prüfungen) → neue Variante
     `SourceKind::DvdVr { root: PathBuf }` (oder direkt eigener `SourceError`).
   - Neuer `SourceError`/Fehlertext (deutsch):
     „DVD-VR-Aufnahme erkannt (DVD_RTAV/VR_MANGR.IFO). DVD-VR wird noch nicht
     unterstützt: Titel und Schnitte stehen in der VR-IFO, und CPRM-verschlüsselte
     Aufnahmen lassen sich nur am Laufwerk entschlüsseln. Bitte die Disc mit
     einem dafür geeigneten Programm sichern.“
     (Keine Versprechen zu MakeMKV, da DVD-VR dort nicht dokumentiert ist;
     kein Verweis auf nicht vorhandene Funktionen.)
   - Sicherheit: `detect_source` darf bei einem Ordner mit sowohl `VIDEO_TS` als
     auch `DVD_RTAV` weiterhin DVD-Video wählen (DVD+VR ist VIDEO_TS-kompatibel).
   - ISO: `iso_markers` erkennt DVD-ISOs über `VIDEO_TS`; ein DVD-VR-ISO
     (`DVD_RTAV`) bleibt wie bisher `Unsupported` — optional Marker
     `"dvdvr"` und gleicher Text (kleine Ergänzung, Test).
2. UI: Die Analyse-Fehlermeldung landet wie andere Quellenfehler in der
   Oberfläche (`NewDisc.svelte`); kein neuer Dialog. Ggf. prüfen, dass der Text
   nicht als „Unbekannter Fehler“ abgefangen wird.
3. Doku: `docs/bluray.md` bzw. `docs/architecture.md`/`docs/project-brief.md`
   (Nicht-Ziele) um DVD-VR ergänzen: erkannt und abgewiesen; echte
   Unterstützung bräuchte libdvdread ≥ 7.1 + libdvdcss ≥ 1.6 (GPL-DLL),
   VR-IFO-Parser und CPRM nur am Laufwerk; Fixtures fehlen.
   `Roadmap/README.md`-Auffälligkeiten: „DVD-VR: nur Erkennung“.

## Tests

- `tests/disc_detect.rs` bzw. passende vorhandene Datei (z. B.
  `tests/source.rs` — prüfen, wo `detect_source`-Tests liegen):
  - Ordner mit leerem `DVD_RTAV/VR_MANGR.IFO` → `Err` mit dem neuen Text
    (oder `SourceKind::DvdVr` + Fehler in der Analyse), kein `Unsupported`.
  - Ordner mit `VIDEO_TS/VIDEO_TS.IFO` **und** `DVD_RTAV/…` → DVD-Video.
  - Ordner mit `DVD_RTAV/` ohne IFO → unverändert `Unsupported`.
  - Groß-/Kleinschreibung `dvd_rtav/vr_mangr.ifo` → erkannt.
  - Kein `ffprobe`/FFmpeg-Aufruf im Fehlerpfad (Fake-Runner zählt Aufrufe = 0).
- `tests/bluray_iso.rs`-Muster: ISO-Blob mit `DVD_RTAV`-Marker → neuer Text
  (falls ISO-Marker ergänzt).

## Manuelles Prüfprotokoll

1. DVD-VR-Disc (unverschlüsselt) im Laufwerk → Meldung erscheint, kein
   Fehlversuch, kein Absturz.
2. CPRM-geschützte DVD-VR → gleiche Meldung (Unterscheidung ohne IFO-Parsing
   nicht nötig).
3. DVD+VR (VIDEO_TS) → läuft weiter als normales DVD-Video.

## Risiken und Alternativen

- Echte Unterstützung (eigenes Vorhaben, nicht Teil dieses Tasks):
  libdvdread 7.1 + libdvdcss 1.6 als optionale DLLs, VR-IFO-Zellen in
  Playlist-Reihenfolge lesen, CPRM nur am Laufwerk; vorher echte Fixtures
  (VR_MANGR.IFO + VRO) beschaffen und Lizenzfrage DLL klären.
- Rohsicherung `-f mpeg -i VR_MOVIE.VRO` bewusst nicht anbieten: ohne
  Titel/Schnitte und bei CPRM unbrauchbar; schlechter als eine klare Meldung.

## Quellen

- DVD-VR-Überblick: https://en.wikipedia.org/wiki/DVD-VR ,
  https://www.pixelbeat.org/docs/DVD-VR/
- libdvdread 7.1 NEWS (VR-IFO-Unterstützung) und libdvdcss 1.6
  (CPRM/libdvdcpxm): https://code.videolan.org/videolan/libdvdread ,
  https://code.videolan.org/videolan/libdvdcss
- jbkempf zur fehlenden offenen DVD-VR-Spezifikation:
  https://jbkempf.com/blog/2026/DVD_VR_edition/
- FFmpeg `dvdvideo` (nur DVD-Video): https://ffmpeg.org/ffmpeg-formats.html#dvdvideo
- DVDFab Passkey for DVD (CPRM als unterstützter Schutz):
  https://www.dvdfab.cn/passkey-for-dvd.htm


## Erkenntnisse für Folge-Agenten

- `SourceKind::DvdVr { root }` (Display „DVD-VR-Aufnahme“) aus `detect_source` (Ordner mit `DVD_RTAV/VR_MANGR.IFO`, Dateinamen case-insensitiv); `SourceError::DvdVr` trägt den wortgleichen Text aus dem Task und wird in `analyze_source_options` **vor** jedem Runner-Aufruf zurückgegeben. `VIDEO_TS/VIDEO_TS.IFO` neben `DVD_RTAV` → weiterhin `DvdFolder` (DVD+VR); `DVD_RTAV` ohne IFO → `Unsupported`.
- ISO: `bluray::iso_markers` liefert `"dvdvr"`, wenn `DVD_RTAV` im ISO-Blob steckt (der bestehende `VIDEO_TS`-Vorrang bleibt); die Analyse antwortet mit demselben `DvdVr`-Fehler.
- UI: `NewDisc.svelte` zeigt `String(e)` direkt an, Tauri reicht `e.to_string()` durch – keine Änderung nötig, der Text erscheint wörtlich.
- Tests: `tests/source_detect.rs` (+8: Erkennung, Wortlaut, 0 Runner-Aufrufe, DVD+VR-Vorrang, ohne IFO, Kleinschreibung, ISO-Marker, ISO-Vorrang).
- Echte DVD-VR-Unterstützung bleibt eigenes Vorhaben: libdvdread ≥ 7.1 (`DVDOpenVideoRecording`) + libdvdcss ≥ 1.6 als optionale GPL-DLLs (Lizenzfrage), VR-IFO-Zellen/Playlists, CPRM nur am Laufwerk (AGID/Bus-Key); frei verfügbare VR_MANGR.IFO+VR_MOVIE.VRO-Fixtures fehlen. Rohsicherung `-f mpeg -i VR_MOVIE.VRO` bewusst nicht angeboten.
