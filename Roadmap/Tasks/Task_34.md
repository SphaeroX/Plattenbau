# Task_34 – Sektorgenaue Rettung (Rettungsmodus, Stufe 3)

## Ziel

Nur fehlende Sektoren statt ganzer Sekunden verlieren: Die Disc wird à la
ddrescue sektorweise gelesen, unlesbare Bereiche werden gefüllt, danach läuft
die vorhandene Pipeline auf dem Rettungsabbild.

## Voraussetzung (bewusst)

Erst beginnen, wenn das manuelle Prüfprotokoll von Task_33 mit einer echten,
verkratzten Disc gezeigt hat, dass der Segment-Neustart nicht reicht (zu große
Lücken, Seek scheitert, Versatz an Nahtstellen). Der Aufwand (FFI zu libdvdcss,
IFO-Zellen, ISO9660, ggf. SCSI Pass-Through) lohnt sich nur dann.

## Hintergrund (Recherche 2026-12-02)

- Windows-Rohzugriff ohne Admin möglich (`\\.\X:`, `ReadFile`, IOCTLs wie in
  libdvdcss/libaacs). Klassentreiber wiederholen intern lange (10–60 s pro
  defektem Sektor, Vermutung); SPTI erlaubt eigene Timeouts.
- DVD: Null-gefülltes Abbild scheitert an fehlenden NAV-Packs im
  `dvdvideo`-Demuxer. Deshalb über `libdvdcss-2.dll` (`dvdcss_open/seek/read`
  mit `DVDCSS_READ_DECRYPT`) die Zellen der PGC linear in eine VOB lesen und als
  `TitleInput::File` exportieren.
- Blu-ray (AACS 1): `.m2ts` der Playlist verschlüsselt kopieren, defekte
  6144-Byte-Units durch 32 TS-Nullpakete ersetzen (unverschlüsselt markiert,
  `aacs_decrypt_unit` lässt sie in Ruhe), dann `bluray:` auf den Ordner (VUK aus
  KEYDB/Cache).
- UHD mit Bus Encryption: keine Sektorrettung möglich.

## Umsetzung (TDD, Skizze)

1. `rescue::sectors`: `trait SectorSource { sector_count; read(lba, buf) }`,
   `FakeSource` mit defekten/flackernden Sektoren.
2. Durchgänge: vorwärts in Blöcken (DVD 32, BD 96 Sektoren), bei Fehler
   wachsend überspringen; Lücken von hinten eingrenzen; Einzelsektoren mit 2–3
   Versuchen; Rest füllen. Mapfile als JSON neben dem Abbild, fortsetzbar;
   Zeitlimit pro Titel (Standard 30 min).
3. `FileSectorSource` (Blu-ray-Dateien), Integrationstest mit echtem libbluray
   auf einer Fixture mit Nullpaket-Unit.
4. `DvdcssSource` (FFI), `dvd::ifo` für PGC-Zellen, optional `SptiSource`.
5. `archive::cleanup_parts` darf Rettungsabbilder nicht wegräumen.

## Tests

- Fehlerfrei, Einzelsektor, großer Block, flackernder Sektor, Fortsetzen aus
  Mapfile, Zeitlimit, Abbruch, BD-Füllung Unit-ausgerichtet, erster/letzter
  Sektor defekt.

## Erkenntnisse für Folge-Agenten

(wird beim Abschluss ergänzt)
