# Task_30 – UHD-Blu-ray (AACS 2.x, Bus Encryption, HDR) – experimentell

## Ziel

UHD-Blu-rays werden erkannt und – wo die Hardware es zulässt – archiviert.
Standard ist verlustfreies Remux, damit HDR/Dolby Vision erhalten bleibt.
Komprimierung ist möglich, aber mit klaren Warnungen. Ohne LibreDrive oder
passende Unit Keys wird ehrlich abgelehnt.

## Hintergrund

- UHD nutzt AACS 2.x mit Unit Keys je Disc (64-Byte-Sätze in
  `AACS/Unit_Key_RO.inf`) statt des VUK-Modells. Ein öffentliches AACS2-
  Host-Zertifikat gibt es nicht; die VID hilft daher kaum.
- **Bus Encryption**: BEE-Discs auf BEC-Laufwerken liefern ohne Read Data Key
  (RDK) verschlüsselte Sektoren. RDK-Caching in KEYDB/libaacs hilft, wenn
  vorhanden. Zuverlässiger ist LibreDrive (MakeMKV), das Bus Encryption
  abschaltet.
- Viele „offizielle“ UHD-Laufwerke brauchen einen Firmware-Flash (z. B. MT1959,
  BU40N 1.03MK) und `SDF.bin`-Mikrocode. Das ist Nutzerarbeit, nicht Teil der
  App.
- **AACS v82** (seit Frühjahr 2025) wird nicht von jeder MakeMKV-Version
  unterstützt. Die Lage ändert sich; Fehler müssen verständlich sein.
- HDR10 ist Metadaten im HEVC-Strom; ein Remux erhält sie. Dolby Vision (RPU)
  überlebt Remux, aber nicht jede Neukodierung. HDR10+ ebenso.
- UHD-Titel sind 66–100 GB groß; ohne Speicherplatzprüfung und Staging endet
  der Job im Nirwana.

## Abhängigkeiten

- Task_29 (MakeMKV als optionales Backend). Vorhanden: `bluray::makemkv`
  (Fund, Version, Lizenz, Roboterparser, `titles`, `mkv_command`) und
  `bluray_backend`. **Noch nicht vorhanden:** LibreDrive-Erkennung, `backup`,
  erzwungener UHD-Vorrang. ISO öffnet MakeMKV nicht – UHD-ISO bleibt bei
  libbluray/Unit Keys.
- Task_23/24 (AACS/BD+-Fehlerbilder).

## Umsetzung (TDD)

1. `bluray::uhd`:
   - `is_uhd(root)`: MKB-Version ≥ 0x40 **oder** `AACS/Content000.cer` **oder**
     `Unit_Key_RO.inf` mit Satzlänge 64 (aus der Dateigröße plausibel), plus
     `BDMV`. Kein Blindraten über Dateigrößen der Disc.
   - `UhdInfo { aacs_version: Option<u16>, bus_encryption_risk: bool,
     unit_keys_known: bool }`; `unit_keys_known` aus KEYDB (`U`-Einträge).
   - `LibreDriveState`: `Available`, `Unavailable`, `Unknown`; aus MakeMKV-
     Meldungen (`MSG` enthält „LibreDrive“), nur wenn MakeMKV vorhanden.
2. Fähigkeitsstufe erweitern: `BlurayLevel::Uhd` nur, wenn UHD-Erkennung **und**
   (LibreDrive oder Unit Keys bekannt) – sonst bleibt es bei der BD-Stufe mit
   UHD-Warnung.
3. Backend-Vorrang: UHD + MakeMKV → MakeMKV, auch bei `auto` (heute fällt
   `auto` nur bei fehlendem Schlüssel/BD+-Material oder komplett unlesbarer Disc
   zurück, siehe `analyze_source_options`). UHD ohne MakeMKV und ohne Unit Keys →
   `BlurayProtected(BusEncryption)` mit Hinweis auf LibreDrive/MakeMKV. UHD als ISO
   ohne Bus Encryption und mit Unit Keys → libbluray erlaubt.
4. Analyse: UHD-Kopf in `SourceAnalysis` (Auflösung, HDR-Format aus ffprobe
   `color_transfer`/`side_data`), Warnung bei fehlendem LibreDrive,
   `AACS v82`-Fehlertext gesondert.
5. Ausgabe:
   - Standardprofil für UHD: Remux (verlustfrei). Kompression nur nach
     ausdrücklicher Wahl, Warnung bei Dolby Vision/HDR10+.
   - Encode-Argumente: `-pix_fmt p010le`, `-profile:v main10`, Farbmetadaten
     `-color_primaries bt2020 -color_trc smpte2084 -colorspace bt2020nc`
     (nur wenn nicht schon im Remux; HDR10+ dynamische Metadaten bleiben beim
     Remux).
   - Speicherplatz: vor dem Start `archive::check_space` mit Faktor 2,2 der
     Titellänge; bei zu wenig Platz sauberer Fehler.
6. Fortschritt/Timeout: UHD liest langsam; keine zu kurzen Timeouts, Abbruch
   muss den Prozess sicher beenden.
7. Doku: Laufwerksliste/Firmware/SDF, AACS v82, HDR/DV-Grenzen, Recht.

## Tests

- `tests/uhd.rs`: Erkennung über MKB, `Content000.cer`, 64-Byte-Satzlänge,
  kein Fehlalarm bei DVD/BD, `unit_keys_known`, LibreDrive-Zustände,
  Backend-Vorrang, `BusEncryption`-Fehler, AACS-v82-Text.
- `tests/uhd_encode.rs`: Remux-Standard, 10-Bit-/Farbargumente, Warnung bei
  DV/HDR10+, Speicherplatzfaktor, zu wenig Platz.
- `tests/keydb.rs`: `U`-Einträge zählen, aber nicht ausgeben.
- `tests/bluray_capability.rs`: `Uhd`-Stufe nur mit Voraussetzungen.
- `tests/ui/NewDiscBluray.test.ts`: UHD-Kopf und Warnungen.

## Manuelles Prüfprotokoll

1. UHD mit LibreDrive-Laufwerk und MakeMKV → Analyse, Remux, HDR bleibt
   (Wiedergabe auf HDR-fähigem Gerät prüfen).
2. UHD ohne LibreDrive, aber mit Unit Keys im KEYDB (ISO) → libaacs-Remux.
3. BEE-Disc auf BEC-Laufwerk ohne RDK → Meldung Bus Encryption.
4. AACS-v82-Disc → Meldung, kein Hänger.
5. Kompression wählen → Warnung bei DV, Bild auf HDR-Gerät prüfen.
6. Wenig freier Platz → Abbruch vor dem Rippen mit klarer Zahl.
7. Nicht-LibreDrive-Laufwerk mit UHD → Hinweis auf Flash/SDF, kein Absturz.

## Risiken und Alternativen

- UHD bleibt fragil: Firmware, Laufwerksrevisionen, AACS-Versionen. Deshalb
  „experimentell“ und nicht Standardversprechen.
- Dolby Vision bei Neukodierung ist ohne `dovi_tool` nicht sicher. Remux
  bevorzugen; Tool später optional.
- Bus Encryption lässt sich ohne LibreDrive nicht allgemein lösen. RDK-Caching
  ist ein Glücksfall, kein Plan.
- Alternative: UHD nur über MakeMKV. Wird faktisch so sein; libaacs bleibt
  Rückfall für ISO/Unit Keys.

## Erkenntnisse für Folge-Agenten

- `is_uhd` braucht `BDMV` **und** einen echten Marker. `Unit_Key_RO.inf` zählt nur,
  wenn die Datei nichtleer, ein Vielfaches von 64 Byte und **nicht komplett
  genullt** ist; unverschlüsselte Retail-Discs haben genau so ein genulltes
  64-Byte-File und dürfen nicht als UHD gelten. `Content000.cer` und MKB ≥ `0x40`
  sind die übrigen Marker.
- `common::fake_bluray_dir` schreibt jetzt MKB `0x30`, damit einfache
  BD-Fixtures nicht versehentlich UHD sind. Wer einen UHD-Fixture braucht, setzt
  Marker selbst (`tests/uhd.rs`, `br_folder` + `mkb`).
- Die UHD-Prüfung läuft **vor** `aacs::prepare`. `auto` geht bei UHD sofort auf
  MakeMKV, sobald das Binary da ist – auch wenn Unit Keys bekannt sind – und nur
  ohne MakeMKV auf den freien Unit-Key-Weg. ISO bleibt immer frei.
- `LibreDriveState` kommt aus `MSG`-Zeilen von `makemkvcon --robot info disc:9999`
  (`libredrive_events`); „not possible/available/unavailable“ senkt auf
  `Unavailable`, jede andere LibreDrive-Meldung gilt als `Available`.
- `BlurayLevel::level_with(Some(&UhdInfo))` ist die einzige Stelle, die `Uhd`
  vergibt; `level()` bleibt der alte Weg ohne UHD-Kontext. `Uhd` nur bei
  `Available` oder `unit_keys_known`.
- HDR wird aus `color_transfer` plus `side_data_list[*].side_data_type` gelesen
  (`hdr_of`), gefüllt nach dem Probe am ersten Titel. DoVi/HDR10+ ersetzen
  HDR10, `bt709` ergibt `None`.
- Encode-UHD hängt an `width >= 3840 && height >= 2160`, unabhängig vom
  Zielframe; nur HEVC bekommt `p010le`/`main10`/BT.2020. H.264 bleibt 8 Bit.
- Remux-Schätzung nutzt 32 Mbps × 2,2 (plus Audio) – das passt zu 66–100 GB bei
  Spielfilmlänge. `check_space` erwartet Bytes, Tests rechnen in
  `1024*1024*1024`.
- Neue Pflichtfelder ziehen Test-Initialisierer mit: `SourceAnalysis.uhd` und
  `VideoInfo.hdr` müssen überall ergänzt werden; clippy mag kein
  `assert_eq!(..., true)`.
- Ohne echtes UHD-Laufwerk bleibt das Handprotokoll offen; automatische Tests
  decken nur Marker, Gating, HDR-Parsing und Kommandoargumente ab.
