# Task_45 – BD+: Generation und Datum aus dem SVM-Header ausweisen

## Ziel

Plattenbau liest aus `BDSVM/00000.svm` das BD+-Erstellungsdatum und die
Generation (wie libbdplus) und zeigt beides in Analyse, Statuskarte und
Diagnosebericht. Bei Generationen, die libbdplus 0.2.0 laut seiner eigenen
Tabelle nur erkennt und nicht getestet hat (Gen ≥ 4), erscheint eine klare
Warnung; der Unterschied zwischen „erkannt“ und „von libbdplus unterstützt“
wird nie verwischt.

## Hintergrund

- Heute: `bluray::bdplus::has_bdplus` prüft nur, ob eine `.svm` existiert;
  `bluray::inspect` setzt `bdplus: bool`. Keine Generation, kein Datum, keine
  Warnung zur Generation. `BlurayDiscInfo` hat kein passendes Feld, die
  Diagnose (`bluray::diagnostics`) nennt nur „BD+-Marker“.
- **BD+ hat kein Generation-Feld im Header.** libbdplus berechnet sie aus den
  Datumsbytes von `BDSVM/00000.svm` (Header, erste 0x18 Bytes): Jahr BE16 @0x0d,
  Monat @0x0f, Tag @0x10; Magic „BDSVM_CC“ @0..7 (Abweichung wird nur geloggt,
  nicht abgelehnt); Sektionslänge BE32 @0x14. Die Generation ist die Anzahl
  der Schwellwerte, die das Datum überschritten hat (Tabelle aus
  `libbdplus 0.2.0`, `src/libbdplus/bdsvm/loader.c::_code_version_check`):
  1 → 2007-06-08, 2 → 2007-12-20, 3 → 2008-04-14, 4 → 2008-08-22, 5 → 2009-02-02,
  6 → 2009-03-31, 7 → 2009-08-18, 8 → 2010-03-06, 9 → 2010-09-03, 10 → 2011-02-28,
  11 → 2011-06-01, 12 und 13 → 2011-11-16 (gleiches Datum, Gen 13 ist deshalb
  nicht unterscheidbar), 14 → 2012-08-07, 15 → 2013-01-25, 16 → 2013-04-30.
  Datum vor 2007-06-08 → Gen 0. Datum nach 2013-04-30 → 16 (Tabelle endet
  dort; alles Neuer ist „Gen 16 oder neuer“).
- libbdplus selbst: Changelog 0.1.0 „Support for BD+ generations 1 and 2“;
  0.2.0 ergänzt keine Generation (nur gecachte Tabellen, Win32). Der Loader
  warnt ab Gen 4 („not tested / supported“), lädt aber trotzdem weiter.
  Die öffentlichen Getter `bdplus_get_code_gen(bdplus_t*)` und
  `bdplus_get_code_date(bdplus_t*)` (beide `int32_t`, -1 bei NULL/Fehler)
  brauchen ein geladenes Handle und eine VID — file-basiertes Lesen im
  Preflight ist einfacher, braucht keine DLL und startet keine VM.
- `convtab/`-Tabellen sind reine Wiedergabe-Caches und liefern keine Generation.
- Aufwand: klein (Header-Parser ~40 LOC), Nutzen: ehrliche Anzeige, „Gen 15“ /
  „gen21“-Marketing lässt sich einordnen; kein neues Abhängigkeitsrisiko.

## Abhängigkeiten

- Task_42 (Header auch aus ISO lesen — die Felder kommen in `BlurayDiscInfo`,
  das aus Ordner wie ISO gefüllt wird).
- keine DLL, kein FFmpeg.

## Umsetzung (TDD)

1. `core/src/bluray/bdplus.rs`:
   - `pub struct BdPlusCode { pub date: u32, pub year: u16, pub month: u8, pub day: u8, pub generation: u8, pub newer_than_table: bool }`
     (Datum `packed YYYYMMDD` als u32, keine `chrono`-Dependency).
   - `pub fn read_code(svm_path: &Path) -> Option<BdPlusCode>`: Datei öffnen,
     mindestens 0x11 Bytes lesen; Datum plausibel (Jahr 2000..=2100, Monat
     1..=12, Tag 1..=31), sonst `None`; Schwellwerttabelle wie oben,
     `generation` = Anzahl überschrittener Schwellen (0..=16),
     `newer_than_table = date > 2013-04-30`.
   - `pub fn code_from_disc(root: &Path) -> Option<BdPlusCode>`: prüft
     `BDSVM/00000.svm` (nur diese Datei, wie libbdplus).
   - `pub fn generation_note(code: &BdPlusCode) -> Option<String>`:
     - Gen ≥ 4: „BD+ Generation {n} ({jahr}): von libbdplus 0.2.0 nur erkannt,
       nicht getestet (Getestet: Gen 1–2); ohne VM/Konvertierungstabelle kann
       das Bild Fehler haben.“
     - `newer_than_table`: „BD+-Datum liegt nach der letzten bekannten
       Generation (2013-04-30) – Behandlung wie Gen 16, tatsächliche Generation
       unbekannt.“
   - `has_bdplus` bleibt; `BlurayDiscInfo` (in `bluray/mod.rs`) bekommt
     `pub bdplus_code: Option<BdPlusCode>` (Default-None, `PartialEq+Eq`;
     `Serialize` nur, wo nötig — `BlurayDiscInfo` ist nicht serialisiert).
     `inspect(root)` und `inspect_iso` (Task_42) füllen es.
2. Analyse (`source/mod.rs`, Ordner-Zweig): Wenn `info.bdplus` →
   `info.bdplus_code.as_ref().and_then(generation_note)` als Warnung anhängen
   (auch wenn Material vorhanden ist: die Warnung nennt Gen/Datum nur bei
   fehlendem Material als „Bild kann Fehler haben“, sonst als Hinweis).
   Der bestehende Warn-/Abbruchpfad `BdPlusState::NeededButUnavailable` bleibt
   unverändert; die Meldung nennt zusätzlich die Generation, wenn bekannt.
3. Statuskarte/Diagnose: `bluray::diagnostics::DiscInfo` um
   `bdplus_generation: Option<u8>` und `bdplus_date: Option<String>` (ISO-Datum
   oder `YYYY-MM-DD`) erweitern; in `to_text()` in die vorhandene Disc-Zeile
   aufnehmen („BD+ Gen 15 (2013-01-25)“). `src/lib/types.ts` und die Stelle in
   `NewDisc.svelte`/`SettingsPage.svelte`, die BD+ anzeigt, ergänzen; Text
   deutsch.
4. Doku: `docs/bluray.md` Tabelle und BD+-Abschnitt um Generation/Datum,
   Schwellenlogik und die Ehrlichkeit (libbdplus-Tabelle endet 2013-04-30,
   unterstützt laut Changelog Gen 1–2) ergänzen; in `Auffälligkeiten`-Stil:
   „DVDFab-Marketing (15. Generation) ist kein Beleg für Support“.

## Tests

- `tests/bdplus.rs`:
  - synthetische SVMs (nur Header, 0x18 Bytes): Datum 2007-06-08 → Gen 1;
    2007-12-20 → 2; 2008-04-14 → 3; 2008-08-22 → 4; 2011-11-16 → 12
    (nie 13); 2013-01-25 → 15; 2013-04-30 → 16; 2013-05-01 → 16 +
    `newer_than_table`; 2007-06-07 → 0; 0x7FFF/0x00 → `None` (unplausibel).
  - Magic „BDSVM_CC“ fehlt → Datum wird trotzdem gelesen (wie libbdplus),
    Magic ist kein Kriterium; Datei < 0x11 Bytes → `None`.
  - `generation_note`: Gen 1/2/3 → `None`; Gen 4 und 16 → Hinweis mit Zahl;
    `newer_than_table` → eigener Hinweis.
  - `code_from_disc`: echtes Verzeichnis mit `BDSVM/00000.svm`; fehlende Datei
    → `None`.
- `tests/bluray_disc_info.rs`: `inspect` setzt `bdplus_code`; Fixture-Helfer
  `fake_bluray_dir` bleibt kompatibel (neues Feld default None).
- `tests/bluray_diagnostics.rs`: `DiscInfo`-Text enthält „BD+ Gen …“;
  `types.ts`-Spiegelung im UI-Test (`tests/ui/`) prüfen, falls Anzeige dort
  getestet wird.

## Manuelles Prüfprotokoll

1. Echte BD+-Disc (Gen 1–7 bekannt): Analyse zeigt „BD+ Gen X (Datum)“;
   FFmpeg-Debug (`BD_DEBUG`) zeigt dieselbe Generation.
2. Disc ohne BD+: kein Feld, keine Warnung.
3. BD+ mit Gen ≥ 4: Hinweis erscheint, die bestehende Risikowarnung bleibt.

## Risiken und Alternativen

- FFI (`bdplus_get_code_gen`) als Alternative verworfen: braucht DLL + VID +
  geladenes Handle und ist im Preflight nicht verfügbar; Header-Parsing ist
  quellgleich zu libbdplus.
- Keine Aussage „unterstützt Generation N“ ableiten: die Tabelle endet 2013,
  neuere Discs werden wie Gen 16 behandelt.

## Quellen

- libbdplus 0.2.0 `src/libbdplus/bdsvm/loader.c` (`_code_version_check`,
  Schwellwerttabelle, Header-Offsets 0x0d/0x0f/0x10, Warnung ab Gen 4),
  `bdplus.h` (`bdplus_get_code_gen`/`bdplus_get_code_date`), `ChangeLog`:
  https://code.videolan.org/videolan/libbdplus/-/blob/0.2.0/src/libbdplus/
- libbluray `bdplus.c` (Marker `BDSVM/00000.svm`):
  https://code.videolan.org/videolan/libbluray/-/blob/master/src/libbluray/disc/bdplus.c


## Erkenntnisse für Folge-Agenten

- `bluray::bdplus::BdPlusCode { date (YYYYMMDD als u32), year, month, day, generation, newer_than_table }` (Serialize/Deserialize, camelCase fürs Frontend). Gelesen wird nur der SVM-Header (0x18 B): Jahr BE16 @0x0d, Monat @0x0f, Tag @0x10; Magic `BDSVM_CC` wird nicht verlangt, ungültige Kalenderdaten (inkl. Tagesgrenzen pro Monat) → `None`. Schwellwerttabelle wie libbdplus 0.2.0; **2011-11-16 steht doppelt**: Datum ab 2011-11-16 ergibt Gen 13, Gen 12 ist nicht erreichbar. Datum nach 2013-04-30 → Gen 16 + `newer_than_table`.
- `generation_note`: zuerst der „neuer als Tabelle“-Hinweis (nennt 2013-04-30), sonst ab Gen 4 der Hinweis „nur erkannt, nicht getestet (getestet: Gen 1–2)“; Gen 0–3 → `None`. `read_code(path)`, `code_from_bytes(&[u8])`, `code_from_disc(root)` (`BDSVM/00000.svm`).
- `BlurayDiscInfo.bdplus_code` wird von `inspect` (Ordner) und `inspect_iso` (UDF-Leser, Limit 16 MiB) gefüllt. `SourceAnalysis.bdplus_code` (serde default, `None` für Nicht-Blu-ray) und Warnungen in beiden Zweigen; `diagnostics::DiscInfo` hat `bdplus_generation`/`bdplus_date`, `to_text` schreibt eine Zeile „BD+ Gen N (YYYY-MM-DD)“.
- Frontend: `BdPlusCode` + `bdplusCode?` in `types.ts`; `NewDisc.svelte` zeigt „Gen N · YYYY-MM-DD“ in der BD+-Zeile; UI-Test in `NewDiscBluray.test.ts`.
- Tests: `tests/bdplus.rs` um 2 Tests erweitert (Header-Fälle Gen 0–16, 2011-11-16 → 13, ungültige Daten, kurzes File, fehlende Magic; Analyse-Warnung bei Gen 4, keine bei Gen 2). `gen` ist in Edition 2024 reserviert — Testvariablen nicht so nennen.
- `cargo fmt`/`clippy` verlangen `is_multiple_of` statt `% n == 0`.
