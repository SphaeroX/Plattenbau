# Task_34 – Sektorgenaue Rettung (Rettungsmodus, Stufe 3)

## Ziel

Nur fehlende Sektoren statt ganzer Sekunden verlieren: Die Disc wird à la
ddrescue sektorweise gelesen, unlesbare Bereiche werden gefüllt, danach läuft
die vorhandene Pipeline auf dem Rettungsabbild.

## Voraussetzung (bewusst)

Ursprünglich erst nach dem Prüfprotokoll von Task_33 geplant. Am 2026-12-03 hat
der Nutzer entschieden, alle Tasks der Reihe nach abzuarbeiten – Task_34 wurde
deshalb ohne echte verkratzte Disc umgesetzt; die Prüfung mit echter Disc steht
im manuellen Prüfprotokoll unten.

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

## Abhängigkeiten (Begründung)

Keine neue Crate. `windows-sys` bekommt das Feature
`Win32_System_LibraryLoader` (`LoadLibraryW`/`GetProcAddress`), um die schon
mitgelieferte `libdvdcss-2.dll` zur Laufzeit zu laden – ohne Link-Abhängigkeit
und ohne zweite Kopie der Bibliothek.

## Manuelles Prüfprotokoll

1. Verkratzte DVD, Job scheitert mit Lesefehler → „Sektorgenau retten“: Abbild
   `job-<id>/item-<n>.vob` wächst, Hinweis „x von y Sektoren unlesbar“, MKV mit
   richtigen Ton-/Untertitelspuren und Sprachen (prüft das Stream-ID-Mapping
   gegen den echten `dvdvideo`-Demuxer), Kapitel stimmen.
2. Abbruch mitten im Lauf, „Sektorgenau retten“ erneut → setzt über die Mapfile
   fort (liest gute Bereiche nicht noch einmal).
3. Dasselbe mit einer Blu-ray (AACS): `item-<n>.bd` mit kopiertem `AACS/`,
   FFmpeg öffnet die Kopie mit dem VUK aus der KEYDB.
4. Sehr stark beschädigte Disc: nach 30 Minuten Zeitlimit-Hinweis, Rest gefüllt.

Offen: Der Entwicklungsrechner hat kein optisches Laufwerk; Punkte 1–4 stehen aus.

## Erkenntnisse für Folge-Agenten

- `rescue::sectors` ist von der Quelle unabhängig (`SectorSource`); Tests nutzen
  Fakes mit Fake-Uhr. Nie pro Lesezugriff über alle Sektoren laufen (Zähler statt
  Neuzählen, Mapfile zeitgesteuert alle 5 s): ein Laufwerk mit 3 Mio. Sektoren
  wurde sonst quadratisch langsam (`grosse_quelle_bleibt_schnell` wacht darüber).
- libdvdcss hält jede Abbilddatei für verschlüsselt; `SEEK_KEY` scheitert dann.
  `DvdTitleSource::open` liest bei Schlüsselfehler den ersten Zellsektor roh und
  macht nur weiter, wenn er unverschlüsselt ist (PES-Scrambling-Bits an 0x14).
  So lässt sich die DLL in Tests gegen eine einfache Datei prüfen.
- Die gerettete VOB ordnet Streams nach erstem Auftreten, `dvdvideo` nach IFO.
  Deshalb `Title.stream_ids` (aus ffprobe `"id"`) und `-map 0:i:0x..?`; beim
  Staging in Analyse-Reihenfolge, damit das spätere Kodieren mit den alten
  Indizes stimmt. Fehlt eine Spur ganz in der VOB, verschieben sich die Indizes
  dahinter (bekanntes Restrisiko, siehe Prüfprotokoll).
- `structural_risk` wird für den geretteten Titel abgeschaltet: dessen
  `-fflags +discardcorrupt` würde `+genpts` der VOB-Eingabe überschreiben.
- Blu-ray-Füllung: 32 × (4 Byte TP_extra_header = 0, TS-Nullpaket PID 0x1FFF);
  Copy-Permission 00 → `aacs_decrypt_unit` lässt die Unit in Ruhe. FFmpegs
  M2TS-Demuxer liest solche Units ohne Fehler (echter Test).
- Winkelblöcke: nur Winkel 1; bei verschachtelten (ILVU) Mehrwinkel-Titeln
  enthält die Zellspanne auch andere Winkel – selten, nicht abgedeckt.
- Abbilder heißen ohne `.part`, damit `cleanup_parts` sie beim Start nicht
  löscht; `cleanup_work_root` entfernt sie mit dem Job.
