# Task_20 – Blu-ray erkennen und Fähigkeiten ehrlich modellieren

## Ziel

Plattenbau erkennt Blu-ray-Quellen (Ordner mit `BDMV`, ISO, Laufwerk) und
beschreibt getrennt, **was die Installation kann**: libbluray vorhanden,
libaacs/libbdplus gefunden, KEYDB vorhanden und wie viele Einträge nutzbar sind,
BD+-VM/Tabellen vorhanden. Die Erkennung entschlüsselt noch nichts, schafft aber
die Grundlage für alle folgenden Tasks und für verständliche Meldungen statt
„keine DVD-Struktur gefunden“.

## Hintergrund

- `source::detect_source` kennt nur `VIDEO_TS` und Dateiendungen; `BDMV`-Ordner
  und Blu-ray-ISOs landen in `Unsupported`.
- Ein pauschales „Blu-ray geht/geht nicht“ wäre gelogen: ohne Schlüssel ist die
  Playlist-Ebene lesbar, der Stream nicht; BD+ braucht zusätzlich VM oder
  Tabellen; UHD braucht mehr.
- libaacs sucht unter Windows ausschließlich in `%APPDATA%\aacs` bzw.
  `%ProgramData%\aacs`; `AACS_HOME` wirkt in 0.12.0 unter Windows nicht.
- Die Disc-ID ist der SHA-1 über `AACS/Unit_Key_RO.inf` und erlaubt eine
  Vorabprüfung, ob ein VUK/Unit-Key bekannt ist. Dafür wird die kleine,
  weit verbreitete Crate `sha1` benötigt (Begründung: kein handgeschriebener
  Krypto-Code; keine Laufzeit-Abhängigkeit).

## Abhängigkeiten

- Task_17 (DLL-Erkennung, `PATH`-Hilfe) als Muster.
- Keine weiteren Tasks.

## Umsetzung (TDD)

1. Neues Core-Modul `bluray` (keine Tauri-Abhängigkeit):
   - `inspect(root) -> BlurayDiscInfo` liest ohne Schlüssel: `BDMV` vorhanden,
     `AACS/MKB_RO.inf` (erste 4 Bytes = MKB-Version, Big-Endian),
     `AACS/Unit_Key_RO.inf`, `BDSVM/00000.svm`, `disc.inf`.
   - `disc_id(root) -> Option<[u8; 20]>` als SHA-1 über `Unit_Key_RO.inf`;
     hexadezimale Ausgabe in Kleinbuchstaben, 40 Zeichen.
   - Konstanten für alle Pfade; alle Funktionen rein und mit Pfadparametern.
2. `source::detect_source` erweitern:
   - Ordner mit `BDMV/index.bdmv` oder `BDMV/PLAYLIST` → `BlurayFolder { root }`;
     wird `BDMV/index.bdmv` direkt gewählt, ist das Wurzelverzeichnis der
     Elternordner.
   - `.iso`: begrenzter Scan (erste 64 MiB) nach ASCII `VIDEO_TS` und `BDMV`.
     `VIDEO_TS` gewinnt bei beiden Treffern (bestehendes Verhalten), nur `BDMV`
     → `BlurayIso`. Kein Treffer → wie bisher `Unsupported`.
   - Laufwerkspfade funktionieren über denselben Ordnerzweig.
3. Fähigkeitsmodell in `bluray`:
   - `BlurayLevel`: `None`, `MetadataOnly`, `Aacs`, `AacsBdPlus`, `Full`.
   - `BlurayCapability { libbluray, aacs_dll, bdplus_dll, keydb: KeydbSummary,
     bdplus_vm, bdplus_tables }`; `level()` leitet ab, ohne zu übertreiben
     (ohne libbluray immer `None`, ohne libaacs höchstens `MetadataOnly`).
   - DLL-Suche neben der App-Exe und neben FFmpeg; `with_bluray_path` stellt den
     App-Ordner vor `PATH` (analog `dvd::with_dll_path`).
4. `ffmpeg`: `Capabilities`/`FfmpegStatus` bekommen `bluray` (Protokoll
   `bluray` aus `-protocols` **und** libbluray-Marker im Binary). `probe_capabilities`
   liest `-protocols` zusätzlich; bestehende Tests werden nur um das Pflichtfeld
   ergänzt.
5. KEYDB-Parser in `bluray::keydb`:
   - Tolerantes Streaming über `KEYDB.cfg`: Kommentare `;`/`#`, beide
     Trennformate (`DISCID = TITEL | V | VUK …` und alt
     `DISCID = MK ; VUK ; …`), Groß-/Kleinschreibung egal.
   - `KeydbEntry { disc_id: String, has_vuk: bool, has_unit_keys: bool }`;
     `KeydbSummary { path, entries, with_vuk, with_unit_keys, modified }`.
     Zusammenfassung wird nach (Pfad, Größe, mtime) gecacht, damit die 100-MB-
     Datei nicht bei jedem Statusaufruf komplett gelesen wird.
   - Pfadauflösung: Einstellung-Override → `%APPDATA%\aacs\KEYDB.cfg` →
     `%ProgramData%\aacs\KEYDB.cfg`; `%APPDATA%`/`%ProgramData%` über
     `std::env` und in Tests über explizite Wurzel.
   - `lookup(disc_id)` liefert nur `has_vuk`/`has_unit_keys`, nie Schlüssel selbst.
6. Tauri-Command `bluray_status` liefert `BlurayStatus` (serialisiert,
   camelCase) mit Fähigkeitsstufe, KEYDB-Zusammenfassung und Klartext-Hinweisen.
7. Settings: `bluray_keydb_path` (Override) und `bluray_keydb_url` (für Task_22),
   validiert in `Settings::validate`.
8. Doku (`docs/bluray.md` verlinken, `docs/architecture.md`, `docs/testing.md`).

## Tests

- `tests/bluray_source.rs`: `BDMV`-Ordner, `index.bdmv` direkt, ISO-Blobs mit
  nur `BDMV`, nur `VIDEO_TS`, beiden Markern, keinem Marker, zu kurze Datei;
  Groß-/Kleinschreibung der Pfade.
- `tests/bluray_capability.rs`: Stufenmatrix (nichts, nur libbluray, libaacs,
  libaacs+BD+, ohne KEYDB, mit leerer KEYDB, mit VUK-Eintrag); `PATH`-Hilfe;
  DLL-Suche in beiden Ordnern; `bluray`-Fähigkeit aus `-protocols` und Marker.
- `tests/keydb.rs`: gültige Meta- und Legacy-Zeilen, Kommentare, Duplikate,
  ungültige Disc-IDs, fehlende VUK, Unit-Keys, Cache-Invalidierung bei
  mtime/Größe, Pfadpriorität, kein Ausgeben von Schlüsseln.
- `tests/bluray_disc_info.rs`: MKB-Version, BD+/AACS-Marker, Disc-ID über
  bekannte Bytes (feste SHA-1-Fixture).
- `tests/bundle_config.rs`: keine Änderung nötig, aber `sha1` muss im
  `Cargo.toml` stehen (Test ergänzen).
- Bestehende Tests nur um neue Pflichtfelder ergänzen.

Fixture-Hilfen: `tests/common/mod.rs` bekommt `fake_bluray_dir()` und
`write_iso_blob()` (nur Bytes, kein Laufwerk).

## Manuelles Prüfprotokoll (kein Blu-ray-Laufwerk im Entwicklungsrechner)

1. Blu-ray-Ordner mit `BDMV` über „Quelle wählen“ öffnen → Quelle wird als
   Blu-ray erkannt, kein „keine DVD-Struktur“.
2. Blu-ray-ISO wählen → ebenso erkannt; eine DVD-ISO weiterhin als DVD.
3. Einstellungen → Blu-ray-Status: Stufe, KEYDB-Pfad, Einträge, fehlende
   Komponenten werden benannt.
4. `%APPDATA%\aacs\KEYDB.cfg` temporär umbenennen → Status „keine KEYDB“, kein
   Absturz, Hinweis auf Beschaffung.
5. PFAD mit einer Fremd-KEYDB testen → Überschreiben in den Einstellungen wird
   verwendet.

## Risiken und Alternativen

- ISO-Schnüffeln per Byte-Suche kann bei exotischen Images irren. Fallback:
  im Zweifel beide Wege probieren und den ersten erfolgreichen nehmen.
- KEYDB-Parsen darf nie bei einer kaputten Zeile abbrechen; jede Zeile zählt
  einzeln.
- Alternative zu `sha1`: eigene Implementierung. Verworfen, weil Krypto-Code
  gepflegt und geprüft werden müsste.

## Erkenntnisse für Folge-Agenten

- `bluray::inspect` liefert `BlurayDiscInfo` (AACS/BD+/MKB/Disc-ID/`disc.inf`) –
  Task_21 muss nichts neu parsen, sondern nur in die Anzeigeform überführen.
  Für `BlurayIso` ist `inspect` sinnlos (Datei, kein Ordner): dort bleiben die
  Angaben leer, es gibt dafür eine eigene Warnung.
- `capability_with(ffmpeg_exe, …)` erwartet den Pfad zur **Exe**; `capability`
  liest `%APPDATA%`/`%ProgramData%` selbst. DLLs werden nur neben Exe und FFmpeg
  gesucht, nie im `PATH` durchsucht.
- Der KEYDB-Cache hängt an (Pfad, Größe, mtime). Tests, die eine Datei zweimal
  mit gleicher Größe schreiben, müssen die mtime verschieben
  (`filetime_bump` in `tests/keydb.rs`), sonst greift der Cache.
- ISO-Erkennung ist eine begrenzte Markersuche (64 MiB, `VIDEO_TS` vor `BDMV`).
  Bestehende Tests, die nur `b"x"` in eine `.iso` schreiben, brauchen jetzt
  `common::write_iso_blob(&[b"VIDEO_TS"])`; `tests/dvd_css.rs` und
  `tests/source_probe.rs` wurden entsprechend angepasst.
- `ffmpeg::Capabilities::from_outputs` hat einen zusätzlichen `protocols`-
  Parameter bekommen; der libbluray-Nachweis ist ein Byte-Marker im Binary
  (`has_bluray_support`) und gehört nicht in die reinen Parser.
- Bewusst noch offen: keine UI (Task_26), keine MPLS-Titel (Task_21), keine
  Entschlüsselung. `analyze_source` liefert für Blu-rays vorerst nur Warnungen.
- Das Entwicklungsgerät hat kein Laufwerk; alle Disc-Prüfungen bleiben manuell
  (Prüfprotokoll oben).
