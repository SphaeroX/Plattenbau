# Task_29 – MakeMKV als optionales Backend

## Ziel

Wer MakeMKV installiert hat, kann es als zweites Entschlüsselungs-Backend
nutzen. Das erhöht die Abdeckung (BD+, verschleierte Playlists, später UHD),
ohne die freie libbluray-Kette zu ersetzen. Ohne MakeMKV bleibt alles wie bisher.

## Hintergrund

- MakeMKV entschlüsselt über einen eigenen, sehr breiten Weg, liefert korrekte
  Playlist-Erkennung und LibreDrive. Es ist Shareware (Blu-ray kostet, Beta
  zeitweise frei) und wird nicht mitgeliefert.
- `makemkvcon` ist skriptbar:
  `--robot info disc:<n>`, `--robot mkv disc:<n> <t> <ziel>`,
  `backup --decrypt disc:<n> <ordner>`. Ausgabe ist maschinenlesbar (CSV mit
  Anführungszeichen-Escaping, Zeilen `DRV:`, `TINFO:`, `CINFO:`, `PRGC/PRGV`).
- `disc:<n>` ist ein Laufwerksindex aus `DRV:`; das Laufwerk muss über den
  Buchstaben zugeordnet werden, nicht über die Reihenfolge geraten.
- Analyse über `info` liefert Titel ohne eigene MPLS-Auswertung. Für den
  freien Weg bleibt Task_21 maßgeblich; MakeMKV ist eine Alternative, kein
  Ersatz für das Titelmodell.
- Lizenz-/Trial-Status und Fehlermeldungen müssen sichtbar sein, sonst rätselt
  der Nutzer.

## Abhängigkeiten

- Task_21/23 (Titelmodell, Blu-ray-Erkennung), Task_26 (Backend-Auswahl in der
  GUI), Task_28 (Diagnose; der Bericht wird um MakeMKV-Pfad, Version und
  Lizenzzustand erweitert).

## Umsetzung (TDD)

1. Neues Modul `makemkv`:
   - `find(exe_dirs, path) -> Option<Makemkv>` sucht `makemkvcon64.exe` und
     `makemkvcon.exe` in `%ProgramFiles%\MakeMKV`,
     `%ProgramFiles(x86)%\MakeMKV`, PATH.
   - `version(runner)` über `--version`; `license_state(stdout/stderr)` erkennt
     „trial“, „expired“, „registered“ ohne Anspruch auf Vollständigkeit.
   - `parse_robot(text) -> Vec<RobotEvent>` für `DRV`, `TINFO`, `CINFO`,
     `PRGC`, `PRGV`, `MSG`; CSV-Parser mit `"`-Escaping und `,`/`;` als
     Trenner (MakeMKV nutzt `,`).
   - `drive_index(events, letter)` ordnet `E:` dem `disc:`-Index zu; ohne
     Treffer Fehler.
   - `Title`-Abbildung: `TINFO` mit ID, Dauer (`H:MM:SS`), Kapiteln, Größe,
     Quelle; `TINFO:2` = Name (leer → „Titel N“).
2. Command-Bau:
   - Info: `makemkvcon --robot --messages=... info disc:<n>` (Ausgabe über
     `ProcessRunner`).
   - Export: `mkv disc:<n> <t> <ziel.part>`; Fortschritt aus `PRGV`/`PRGT`.
   - Staging/Backup für komprimierte Profile: `backup --decrypt disc:<n>
     <workdir>` einmal pro Disc, danach pro Titel aus dem Ordner lesen.
3. Backend-Auswahl `bluray_backend` (`auto` | `libbluray` | `makemkv`):
   - `auto`: libbluray zuerst; bei `MissingKey`, `BdPlusMissing` oder
     wiederholtem Fehlschlag einmal MakeMKV anbieten/verwenden, wenn vorhanden.
   - `makemkv`: Analyse und Export nur über MakeMKV.
   - Status: gefunden/nicht gefunden, Version, Lizenz, Pfad; klare Hinweise.
4. Export-Integration:
   - `TitleInput::MakeMkvTitle { disc_index, title_id }` (nur zur Laufzeit, wird
     serialisiert, damit Queue-Neustarts funktionieren).
   - `export::run_stage` erkennt das Backend und schreibt `.part`; danach
     Umbenennen wie gehabt. Encoding liest die erzeugte Datei.
   - Abbruch/Eject/Fehler: Prozess beenden, `.part` löschen, Job fehlschlagen.
5. GUI: Auswahl in den Einstellungen, Statuskarte, Hinweis auf Shareware und
   Lizenz, Fallback-Dialog bei fehlendem Schlüssel. `bluray::diagnostics`
   ergänzt MakeMKV-Pfad, Version und Lizenzzustand (weiter ohne Schlüssel).
6. Doku: EULA/Preis, kein Bundling, Grenzen, Datenschutz (MakeMKV kontaktiert
   ggf. eigene Server).

## Tests

- `tests/makemkv.rs`: Fund in beiden Programmpfaden und PATH, Priorität,
  Version/Lizenz-Zustände, Roboterparser (Anführungszeichen, Kommas, Semikola,
  kaputte Zeilen, UTF-8), Dauer-/Größenparser, Laufwerkszuordnung (Treffer,
  kein Treffer, mehrere Laufwerke), Command-Bau, Fortschritt, Backend-
  Automatikmatrix.
- `tests/makemkv_export.rs`: `mkv`-Aufruf, `.part`, Umbenennen, Fehler löscht
  Teil-Datei, Abbruch, Encoding aus erzeugter Datei, Queue-Neustart mit
  gespeichertem `TitleInput`.
- `tests/ui/SettingsBluray.test.ts`: Backend-Auswahl und Hinweis.
- Ohne installiertes MakeMKV bleiben alle Tests grün (Fake-Runner/Pfade).

## Manuelles Prüfprotokoll

1. MakeMKV installieren, Status zeigt Version und Lizenzzustand.
2. `auto` + Blu-ray ohne KEYDB → Hinweis, MakeMKV wird angeboten, Analyse
   gelingt.
3. `makemkv` fest einstellen → Analyse/Export über MakeMKV; Datei abspielbar.
4. Trial abgelaufen → verständliche Meldung, kein Endlos-Retry.
5. MakeMKV deinstallieren → Status „nicht gefunden“, freier Weg unverändert.
6. Komprimiertes Profil → Backup/Staging, danach Encoding, Aufräumen.
7. Abbruch mitten im Rippen → kein Prozessrest, keine `.part`-Leiche.

## Risiken und Alternativen

- MakeMKV ist kostenpflichtig und kann sich ändern. Kapselung im Modul hält den
  Rest frei.
- `disc:`-Indizes sind flüchtig. Immer über den Laufwerksbuchstaben auflösen und
  vor dem Start prüfen.
- Roboterausgabe ist nicht formal garantiert. Parser tolerant halten, aber
  Pflichtfelder validieren.
- Alternative: libmmbd als DLL-Ersatz. Verworfen als Standard, weil es
  MakeMKV-DLLs in den FFmpeg-Pfad mischt und die Lizenz-/Trial-Lage versteckt;
  kann später ergänzt werden.

## Erkenntnisse für Folge-Agenten

- `makemkvcon --robot` liefert `DRV:`-Zeilen mit Laufwerksbuchstabe an Feld 6; der
  `disc:`-Index ist die Feld-1-Zahl. Immer über den Buchstaben auflösen (Test
  `maps_drive_letters_to_disc_indexes`), nie über die Reihenfolge.
- `PRGV` hat drei Felder (`aktuell, ?, max`); der Fortschritt rechnet gegen das
  dritte Feld, sonst bleibt er bei 0. `PRGC` wird bewusst verworfen.
- `--version` schweigt bei registrierter Lizenz. Leere Lizenzausgabe heißt
  registriert; „evaluation/trial“ und „expired“ werden getrennt gemeldet.
- `TINFO:2` kann leer sein → Rückfall auf „Titel N“, sonst leere Tabellenzellen.
- Der `.part`-Weg läuft über `run_stage`/`run_export` und `archive::part_path`;
  Fehler/Abbruch löschen die Teil-Datei, Erfolg benennt um. Encoding liest die
  fertige Datei, ein FFmpeg-Remux entfällt ohne Range.
- Backend-Wahl nur in `AnalyzeOptions`; `auto` fällt ausschließlich bei fehlendem
  Schlüssel/BD+-Material oder komplett unlesbarer Disc auf MakeMKV zurück und
  schreibt den Grund als Warnung. ISO bleibt beim freien Weg (MakeMKV öffnet
  keine Images) – Task_30/31 nicht darauf aufbauen.
- Diagnose: MakeMKV-Pfad/Version/Lizenz in `DiagnosticInput` ohne Schlüssel;
  `common_base` bezieht den Exe-Ordner ein, sonst bleibt der Pfad anonym sichtbar.
- Nicht gebaut: `backup --decrypt`-Staging, UHD/Trial-Sperren, libmmbd. Wenn
  Staging nötig wird, einmal pro Disc in den Work-Ordner rippen und die Titel
  daraus lesen; `TitleInput` dafür um einen Ordner-Fall erweitern.
- **Offen (manuell):** MakeMKV ist hier nicht installiert. Handprotokoll aus dem
  Task (Lizenzzustand, `auto`-Ausweichweg, Abbruch, Deinstallation) steht aus.

