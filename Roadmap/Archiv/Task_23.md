# Task_23 – AACS-geschützte Blu-rays entschlüsseln

## Ziel

AACS-geschützte Blu-rays werden entschlüsselt, sofern ein passender Schlüssel
bekannt ist. Analyse, Export, Staging und Warteschlange nutzen dasselbe
Vorbereitungsverfahren. Fehlt der Schlüssel, gibt es eine Blu-ray-spezifische,
verständliche Meldung mit Disc-ID und Handlungsweg statt „DVD kopiergeschützt“.

## Hintergrund

- libbluray entschlüsselt über libaacs; der einzige stabile Weg ist der VUK
  (oder Unit Keys) aus der KEYDB. Das Host-Zertifikat in libaacs ist oft
  gesperrt und liefert ohne Laufwerk keine VID.
- Der VUK genügt, um alle Unit Keys abzuleiten; die Disc-ID (`SHA-1` über
  `AACS/Unit_Key_RO.inf`) erlaubt die Vorabprüfung ohne Entschlüsselung.
- Unverschlüsselte Discs haben eine genullte `Unit_Key_RO.inf` (Disc-ID
  `ec6afe5df8a1325068b95313f82bd72c09d4f963`); libaacs überspringt sie, sie
  dürfen nicht als „Schlüssel fehlt“ gelten.
- BD+ ist ein zweiter, unabhängiger Schritt (Task_24). AACS allein kann bei
  BD+-Discs scheinbar funktionieren und trotzdem Bildfehler liefern.
- `CommandSpec` kann Umgebung und `PATH` setzen; DLLs müssen vor dem
  Standardpfad gefunden werden, sonst greift eine veraltete System-DLL.

## Abhängigkeiten

- Task_20 (Fähigkeiten, KEYDB, Disc-ID).
- Task_21 (Blu-ray-Titel und `TitleInput`).
- Task_22 (DLLs, KEYDB-Pfad).

## Umsetzung (TDD)

1. `bluray::prepare`:
   - `PreparedDisc { disc_id: Option<String>, state }`; `DiscKeyState`:
     `Unencrypted`, `KeyPresent { unit_keys: bool }`, `KeyMissing`,
     `NoKeydb`, `AacsUnavailable`, `Corrupt(String)`.
   - `prepare(root, ffmpeg)`: liest Disc-Merkmale, berechnet die Disc-ID,
     prüft DLLs (`bluray::find_dll`) und KEYDB-Eintrag über
     `bluray::setup::SetupPaths` → `keydb_path()` → `keydb::lookup`, ohne
     Schlüssel zu loggen. `keydb::lookup`/`parse_keydb` verstehen seit Task_22
     Disc-IDs mit und ohne `0x`-Präfix.
   - `with_support(command, ffmpeg)`: `bluray::with_bluray_path` (Task_20)
     wiederverwenden und um den FFmpeg-Ordner ergänzen (dedupliziert,
     App-Ordner bleibt vorn), damit libbluray die DLLs findet.
2. `source::probe_title` für `BlurayTitle`:
   - Vorab `prepare`. `Unencrypted`/`KeyPresent` → ffprobe
     (`-playlist N`, `bluray:pfad`) mit `with_support`.
   - `KeyMissing`/`NoKeydb`/`AacsUnavailable` → kein ffprobe, Titel bleibt
     unlesbar mit Grund; die Analyse läuft mit den Metadaten aus Task_21 weiter.
     (Task_21 liefert die Titel bereits ohne Probe; `probe_title` wird dort
     **nicht** aufgerufen, der Analysezweig endet vorher.)
   - Bei AACS-Fehler trotz Schlüssel genau ein Wiederholungsversuch; danach
     `BlurayProtected` mit Grund.
   - Erfolgreicher ffprobe-Befund ersetzt die STN-Vorbelegung des Titels
     (Spuren, Kapitel, Laufzeit).
3. Neuer Fehlertyp `SourceError::BlurayProtected { disc_id: Option<String>,
   reason: BlurayProtectionReason }` mit `Display`-Texten:
   - `MissingKey`: „Für diese Blu-ray (Disc-ID …) ist kein Schlüssel bekannt.
     Aktualisieren Sie die Schlüsseldatenbank in den Einstellungen …“
   - `HostCertRevoked`: Sperrliste/Zertifikat, VUK nötig.
   - `BdPlusMissing` (Task_24), `BusEncryption` (Task_30), `Generic`.
   Disc-ID ist kein Geheimnis; Schlüssel werden nie ausgegeben.
4. `UnreadableTitle.reason` und `SourceAnalysis.warnings` mit Blu-ray-Texten;
   `unreadable_reason` erweitern. Ist **kein** Titel lesbar und die Disc
   verschlüsselt → `BlurayProtected`; sind nur einzelne Titel betroffen, bleibt
   die Analyse mit Warnungen bestehen (wie bei DVDs).
5. `export::input_for`/`TitleInput::input_args`-Umfeld: Blu-ray-Titel setzen
   `with_support`, kein `DVDCSS_METHOD`. Gilt automatisch für Staging/Queue,
   weil sie `ExportJob` mit demselben `Title` bauen.
6. `drives::classify_read_error`: neue Blu-ray-Marker (`aacs`, `unit key`,
   `volume id`, `mkb`, `decryption key`, `revoked`, `bus encryption`, `bd+`,
   `libaacs`, `libbdplus`) auf `ReadIssue::CopyProtected`; DVD-Marker bleiben.
   Reihenfolge so, dass „No media“ weiterhin gewinnt.
7. `SourceAnalysis`/`Title` tragen `needsKey`/`disc_id`, damit die GUI (Task_26)
   den Zustand erklären und eine KEYDB-Aktualisierung anbieten kann.
8. `bluray_status` um den letzten Disc-Zustand ergänzen; Doku aktualisieren.

## Tests

- `tests/bluray_aacs.rs`:
  - Schlüssel vorhanden → ffprobe mit `-playlist`, URL, `PATH`; Titel gefüllt.
  - Schlüssel fehlt → kein ffprobe, `BlurayProtected(MissingKey)`, Disc-ID im
    Text, übrige Titel bleiben.
  - Unverschlüsselte Disc-ID → Erfolg ohne KEYDB.
  - AACS-Fehler, dann Erfolg → genau ein Retry, Titel da.
  - AACS-Fehler zweimal → `BlurayProtected`, kein Endlos-Retry.
  - Teilausfall über mehrere Playlists → Warnung + unlesbarer Eintrag.
  - Keine lesbaren Titel → Gesamtfehler `BlurayProtected`.
  - `prepare` bei fehlender DLL/KEYDB.
- `tests/bluray_input.rs`: Export-Argumente (Reihenfolge `-playlist`, `-i`,
  `bluray:`), `PATH` vorangestellt, kein `DVDCSS_METHOD`.
- `tests/drives.rs` (erweitern): neue AACS-/BD+-Fehlertexte, „No media“-Vorrang.
- `tests/dvd_css.rs` bleibt unverändert grün (DVD-Verhalten identisch).
- `tests/queue.rs`/`tests/export*.rs`: Blu-ray-Titel durchlaufen Staging/Queue
  mit denselben Umgebungsvariablen (Fake-Runner, kein echter Prozess).

## Manuelles Prüfprotokoll

1. AACS-Blu-ray mit VUK in der KEYDB einlesen → Titel, Spuren und Kapitel
   erscheinen; Status „AACS: Schlüssel vorhanden“.
2. Export eines Titels → Datei ist abspielbar, keine Klötzchen.
3. Disc ohne KEYDB-Eintrag → Meldung nennt Disc-ID und KEYDB-Weg; die
   Titelliste bleibt sichtbar.
4. KEYDB aktualisieren, Analyse wiederholen → Titel werden lesbar, ohne
   App-Neustart (Status neu laden).
5. Unverschlüsselte Blu-ray → keine Schlüsselwarnung.
6. Blu-ray-ISO mit VUK → wie Disc; ohne VUK → Meldung wie oben.
7. `libaacs.dll` umbenennen → Status „AACS nicht verfügbar“, nur Metadaten.

## Risiken und Alternativen

- Falsche oder veraltete DLLs in `System32` können Abstürze verursachen. Der
  App-Ordner steht vorn; Status zeigt die geladene Quelle.
- Ein bekannter VUK kann durch fehlerhafte KEYDB-Zeilen unbrauchbar sein. Der
  Parser (Task_20) validiert Länge und Hexzeichen; Task_22 hat das `0x`-Präfix
  des echten FindVUK-Formats ergänzt. Weitere Formate nicht raten.
- Eine installierte, aber unpassende KEYDB (leer, fremde Disc-ID) ergibt
  `KeyMissing`, nicht `Corrupt`. `Corrupt` nur bei unlesbarer Datei.
- libaacs kann bei gesperrtem Host-Zertifikat und unbekanntem VUK nicht
  rechnen. Das ist erwartbar und wird erklärt, nicht als Bug behandelt.
- Alternative: eigene AACS-Implementierung. Zurückgestellt, libaacs ist reifer.

## Erkenntnisse für Folge-Agenten

- `bluray::aacs::prepare`/`prepare_with` sind die einzige Vorabprüfung; `prepare`
  liest `APPDATA`/`PROGRAMDATA`, `prepare_with` nimmt die Wurzeln für Tests.
  Rückgabe ist `PreparedDisc { disc_id, state }`; nur `Unencrypted` und
  `KeyPresent` sind probe-fähig.
- `SourceError::BlurayProtected` wird nur geworfen, wenn Playlists existierten und
  **kein** Titel lesbar wurde. Teilausfälle bleiben `Ok` mit Warnung und
  `unreadable`-Eintrag. Ein einzelner unlesbarer Titel bricht die Analyse nie ab.
- Der AACS-Retry ist auf genau einen Versuch je Titel begrenzt und nur bei
  `ReadIssue::CopyProtected`. Ohne AACS-Text im stderr gibt es keinen Retry.
- `with_support` (aacs) hängt den FFmpeg-Ordner vorn an `PATH`; `export::
  input_with_range` braucht jetzt `ffmpeg` als dritten Parameter. Blu-ray setzt
  nie `DVDCSS_METHOD`, DVD-Verhalten bleibt unverändert.
- `keydb::key_value` akzeptiert `0x`-Präfixe und `<anzahl>-0x…`-Unit-Keys;
  `M`/`I`-Schlüssel zählen nicht als VUK/Unit-Key. Ohne Marker gilt der erste
  Schlüssel als VUK, weitere als Unit-Keys (Altformat).
- Echte KEYDB: Unit-Keys sind nur mit `U`-Marker vorhanden; 190.816 Einträge
  (12/2026). `KeyPresent { unit_keys }` ist nur ein Hinweis, kein Muss.
- `bluray_status.last_disc` (`DiscStatus`) wird vom Analyse-Command gesetzt und
  enthält Disc-ID und Grund, nie Schlüssel. Die GUI (Task_26) nutzt das für die
  Fehlerkarte.
- `disc_id` ist der SHA-1 über `AACS/Unit_Key_RO.inf`; die genullte Datei hat die
  feste ID `ec6afe5df8a1325068b95313f82bd72c09d4f963` und gilt als unverschlüsselt.
- Tests brauchen echte DLL-Dateien nicht: `prepare` prüft nur Existenz. `PATH`
  wird über den übergebenen ffprobe-Pfad abgeleitet, deshalb pro Test ein eigener
  App-Ordner (`app_exe`-Helfer).
- Manuell offen (kein Laufwerk): echter VUK-Treffer, Export-Sichtprüfung,
  KEYDB-Aktualisierung im laufenden Betrieb, ISO, umbenannte DLL.
