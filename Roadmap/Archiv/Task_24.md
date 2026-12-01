# Task_24 – BD+ erkennen und mit VM oder Tabellen entschlüsseln

## Ziel

Discs mit BD+ werden korrekt behandelt: mit vorhandener VM oder gecachten
Konvertierungstabellen werden sie entschlüsselt; fehlt beides, wird das klar
gemeldet und nicht als „erfolgreich“ ausgegeben. BD+ wird nie mit AACS
verwechselt.

## Hintergrund

- BD+ legt `BDSVM/*.svm` auf die Disc. Ohne VM oder Tabelle entschlüsselt
  libaacs zwar AACS, aber der Videostrom bleibt durch BD+ „verschoben“ – FFmpeg
  meldet Erfolg, das Bild hat Klötzchen, Springpunkte oder fehlende Frames.
- libbdplus 0.2.0 unterstützt gecachte Tabellen und lädt sie unter Windows aus
  `%APPDATA%\bdplus\convtab` (Dateiname an den Medien-Key gebunden). VM-Dateien
  liegen unter `%APPDATA%\bdplus\vm0`.
- Tabellen sind kleiner und schneller als die VM, sind aber an eine Disc-Familie
  gebunden und decken nicht jede Disc ab. Fehlt die passende Tabelle, muss die
  VM greifen.
- BD+-VM-Dateien sind Fremdmaterial ohne eindeutige Lizenz; sie werden separat
  beschafft. Tabellen sind Ableitungen aus Discs.
- BD+ ist bei UHD ebenfalls verbreitet; die AACS-2-Hürde (Task_30) kommt hinzu.

## Abhängigkeiten

- Task_22 (libbdplus, Verzeichnisse).
- Task_23 (AACS-Vorbereitung, `bluray::aacs::prepare`/`with_support`,
  `SourceError::BlurayProtected` mit `BdPlusMissing`; `bluray_status.last_disc`).

## Umsetzung (TDD)

1. `bluray::bdplus`:
   - `has_bdplus(root)` prüft `BDSVM/*.svm` (mindestens eine Datei, Größe > 0).
   - `vm_state()`: `Missing`, `Partial` (Ordner da, aber keine/leere Dateien),
     `Ready` (mindestens eine nichtleere Datei, `BUDA.xml` vorhanden).
   - `table_state()`: `Missing`, `Ready(count)` über `convtab/*.bin`.
   - `state(dll_present)` → `BdPlusState { None, NeededButUnavailable,
     VmReady, TablesReady }`; ohne libbdplus immer `NeededButUnavailable`.
   - `with_support` ruft `bluray::aacs::with_support` (setzt den FFmpeg-Ordner
     vor `PATH`, dedupliziert) und bleibt sonst zustandslos – libbluray lädt
     `libbdplus.dll` selbst.
2. `bluray_status`: BD+-Zustand, Anzahl Tabellen, VM-Zustand, Quelle
   (`tables`/`vm`), Pfade neben dem bestehenden `last_disc`.
3. `scripts/fetch-bdplus.ps1`:
   - `-VmArchive <url> [-Sha256 <hex>]` entpackt nach
     `%APPDATA%\bdplus\vm0`; prüft `BUDA.xml` und nichtleere Dateien.
   - `-TableArchive <url> [-Sha256 <hex>]` entpackt `*.bin` nach
     `%APPDATA%\bdplus\convtab`.
   - Standardziele über `%APPDATA%`, atomar in Temp entpacken, dann verschieben;
     bestehende Dateien ergänzen, nicht löschen.
4. Analyse/Export:
   - BD+-Disc + `VmReady`/`TablesReady` → normal entschlüsseln, Quelle im
     Status/Protokoll vermerken.
   - BD+-Disc + `NeededButUnavailable` → AACS weiter versuchen; bei Erfolg
     alle Titel mit `bdplus_risk = true` markieren, Warnung: „BD+ erkannt, aber
     VM/Tabellen fehlen – Bild kann Fehler haben.“
   - Einstellung `bluray_allow_bdplus_risk` (Standard `true`). Ist sie `false`,
     liefert die Analyse `BlurayProtected(BdPlusMissing)` statt riskanter Titel.
   - BD+ ohne AACS-Schlüssel → zuerst `MissingKey` (AACS ist Voraussetzung).
5. `Title` bekommt `bdplus_risk: bool`; `SourceAnalysis` `bdplus`-Zustand.
   Export-Warnungen bleiben erhalten (Queue `warnings`).
6. Kein automatisches Nachladen im Analysepfad; nur Status/Command
   `bluray_bdplus_state` für die GUI.
7. Doku: Beschaffung, Grenzen, Lizenzhinweis, warum Erfolg ohne BD+ trügt.

## Tests

- `tests/bdplus.rs`: Erkennung (kein `BDSVM`, leeres `BDSVM`, eine/mehrere
  `*.svm`), VM-Zustände, Tabellenzählung, Zustandsmatrix mit/ohne DLL,
  `allow_bdplus_risk` an/aus, Warnung + Flag bei fehlender Komponente, Vorrang
  von `MissingKey`, Export läuft mit `with_support`.
- `tests/bundle_config.rs`: `fetch-bdplus.ps1` vorhanden, Zielordner und
  Prüfungen enthalten.
- `tests/bluray_capability.rs`: BD+-Zustand senkt/erhöht die Stufe korrekt
  (`Aacs` bleibt bei fehlendem BD+, `Full` nur mit BD+).
- `tests/ui/BlurayStatus.test.ts` (Task_26 vorbereitend): BD+-Warnung sichtbar.

## Manuelles Prüfprotokoll

1. BD+-Disc ohne VM/Tabellen → Warnung, Export möglich, Bildfehler sichtbar;
   Status nennt fehlende Komponenten.
2. `vm0` aus einem vertrauenswürdigen Archiv einspielen → Status „VM bereit“;
   dieselbe Disc erneut analysieren → keine BD+-Warnung, Bild sauber.
3. Passende Tabelle statt VM → Status „Tabelle bereit“, Bild sauber, schnellerer
   Start.
4. `libbdplus.dll` umbenennen → Status „BD+ nicht verfügbar“.
5. `allow_bdplus_risk=false` → BD+-Disc ohne Material liefert eine Meldung
   statt riskanter Titel.
6. BD+-Disc ohne KEYDB → Meldung „Schlüssel fehlt“, nicht „BD+ fehlt“.

## Risiken und Alternativen

- Tabellen passen nicht immer (andere Pressung/MK). Deshalb VM bevorzugen, wenn
  vorhanden, und Tabellen nur als Abkürzung.
- BD+-VM-Dateien sind nicht offiziell verteilbar; Download bleibt manuell bzw.
  optional.
- Fehlerbilder sind ohne Referenz schwer zu erkennen. Ein kurzer Probelauf
  (30 s) mit Sichtprüfung bleibt im Prüfprotokoll.
- Alternative: BD+ immer nur über MakeMKV (Task_29). Wird als Fallback genutzt,
  ist aber kein Ersatz für den freien Weg.

## Erkenntnisse für Folge-Agenten

- `bluray::bdplus::has_bdplus` zählt nur **nichtleere** `*.svm`; leere Verzeichnisse
  oder 0-Byte-Dateien sind kein BD+. `vm_state` braucht `BUDA.xml` **und** eine
  nichtleere `.svm`, sonst `Partial`; `convtab` zählt nur `*.bin`.
- `state()` nimmt Disc-Wurzel, BD+-Materialordner und DLL-Anwesenheit. Für ISO
  gibt es (noch) keinen BD+-Status; die Analyse setzt `bdplus = None`.
- Reihenfolge: AACS-Blockade (`MissingKey`/`NoKeydb`/`AacsUnavailable`) gewinnt
  immer; erst danach greift `allow_bdplus_risk`. Bei `false` wird ohne ffprobe
  mit `BdPlusMissing` abgebrochen, bei `true` zählt nur eine Warnung plus
  `Title.bdplus_risk`.
- `AnalyzeOptions` hat jetzt `bdplus_dir` und `allow_bdplus_risk` (Default via
  manuellem `Default` = `true`). `analyze_source_with_rules` nutzt diesen Default.
- `BdPlusState`, `VmState`, `TableState` müssen `Serialize` **und** `Deserialize`
  können, weil `SourceAnalysis` deserialisierbar ist.
- Das Skript validiert Material und ergänzt ohne Löschen; `BdPlusMaterial::source`
  bevorzugt `vm`. Ohne `-Sha256` warnt es nur.
- Die GUI/Queue (Task_26) muss `bdplusRisk` sichtbar halten; ein grüner Export
  ohne Material ist kein Beweis für ein sauberes Bild.
- Manuell offen: echte BD+-Disc mit/ohne VM, Sichtprüfung der ersten 30 s,
  `libbdplus.dll` umbenennen, Schalter aus/an. Kein Laufwerk und kein
  VM-/Tabellenarchiv im Entwicklungsrechner verfügbar.
