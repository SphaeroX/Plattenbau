# Task_22 – libaacs, libbdplus und KEYDB beschaffen und einrichten

## Ziel

Die Entschlüsselungsbibliotheken liegen neben der App, werden zuverlässig
gefunden und die Community-Schlüsseldatenbank lässt sich sicher nach
`%APPDATA%\aacs\KEYDB.cfg` holen bzw. aktualisieren. Vorhandene KEYDB-Dateien
anderer Programme werden übernommen. Ohne Schlüssel bleibt die App lauffähig und
erklärt den Zustand.

## Hintergrund

- libbluray lädt libaacs/libbdplus zur Laufzeit; ohne die DLLs bleibt nur
  Metadatenzugriff (Task_21).
- libaacs bringt selbst keine Schlüssel mit. Die FindVUK-Datenbank ist die
  einzige breite, freie Quelle; sie ist groß, häufig aktualisiert und gelegentlich
  überlastet.
- Unter Windows sucht libaacs ausschließlich in `%APPDATA%\aacs` und
  `%ProgramData%\aacs`. Ein `AACS_HOME`-Patch wirkt in 0.12.0 nur auf
  macOS/Linux. Deshalb wird dorthin geschrieben und der Einstellungspfad nur als
  Override angeboten.
- Die KnugiHK-Builds sind LGPL, für x64 gebaut und linken libgcrypt/libgpg-error
  statisch; es genügen `libaacs.dll` und `libbdplus.dll`. Release
  `0.12.0-0.2.0-20260715` ist der Ausgangspunkt.
- Lizenztexte und Quellenhinweise müssen beiliegen. Die Binaries sind bereits in
  `.gitignore` (`src-tauri/binaries/`).

## Abhängigkeiten

- Task_20 (Pfade, Fähigkeitsmodell, Settings-Felder).

## Umsetzung (TDD)

1. `scripts/fetch-bluray.ps1` nach dem Muster von `fetch-ffmpeg.ps1`:
   - Feste Release-URL und SHA-256 des Archivs als Konstanten, Download nur über
     HTTPS, Prüfsumme vor dem Entpacken.
   - `tar.exe`/`Expand-Archive` nach Temp, `winx64\libaacs.dll` und
     `winx64\libbdplus.dll` nach `src-tauri/binaries/`, Lizenzdateien als
     `AACS-LICENSE.txt`/`BDPLUS-LICENSE.txt` mit Version, URL, SHA-256, Quelle
     und vollständigem Lizenztext.
   - Prüfen: beide DLLs vorhanden, PE-Maschinentyp `x86_64` (Header-Read),
     keine Importe außer System-DLLs (`dumpbin /imports` oder `objdump -p`).
   - Am Ende `aacs_info.exe -v` (falls im Archiv) zur Ladeprüfung ausführen.
2. `scripts/fetch-keydb.ps1`:
   - Quelle `https://fvonline-db.bplaced.net/fv_download.php?lang=eng` (Spiegel
     `https://bluray.beandog.org/findvuk` als Fallback), ZIP muss
     `keydb_eng.zip`/`KEYDB.cfg` enthalten.
   - Ziel `%APPDATA%\aacs\KEYDB.cfg`; atomar über `.part` + `Move-Item`, alte
     Datei als `KEYDB.cfg.bak` behalten, nie eine gültige Datei zerstören.
   - `-IfStaleDays 14`: bei jüngerer Datei nichts tun. Ausgabe: Einträge
     gesamt/mit VUK, Datum. HTTP-Fehler (503/429) verständlich melden, Retry
     mit kurzer Pause.
   - Keine Schlüssel ausgeben.
3. `bluray::setup`:
   - `config_dir()`/`keydb_path()`/`bdplus_dir()`/`convtab_dir()`/`vm_dir()`
     zentral, mit Override und Umgebungswurzel für Tests.
   - `ensure_dirs()` legt `%APPDATA%\aacs` und `%APPDATA%\bdplus\convtab`,
     `…\vm0` an (nur bei Bedarf).
   - `download_keydb(url, stale_days, runner/hook)`: Statuswerte
     `Updated`, `Fresh`, `Failed(String)`; Download über `HttpClient` (Cache aus,
     Größenlimit, Timeout) statt PowerShell, damit Fehler testbar sind und die
     GUI Fortschritt zeigen kann. Das PS-Skript bleibt für die Erstinstallation.
   - `install_keydb(bytes, path)`: atomar, maximale Größe (z. B. 512 MiB),
     mindestens eine gültige Zeile, sonst Fehler.
4. Bundling: `tauri.conf.json` `resources` um die beiden DLLs neben die Exe
   ergänzen; `scripts/third-party-licenses.mjs`, `verify-bundle.ps1` und
   `tests/bundle_config.rs` prüfen DLLs und Lizenzdateien.
5. Settings/Command: `bluray_auto_update` (Standard `false`); die Felder
   `bluray_keydb_url` und `bluray_keydb_path` samt Validierung stehen bereits aus
   Task_20 und werden nur ergänzt, nicht neu angelegt. Command
   `bluray_keydb_update` (nur auf Knopfdruck, Task_26 verdrahtet die GUI).
   Die Pfadauflösung liegt schon in `bluray::keydb::resolve_keydb_path`
   (Override → `%APPDATA%` → `%ProgramData%`) – `bluray::setup` nur darauf
   aufsetzen, nicht duplizieren.
6. Doku: Beschaffung, Pfade, Lizenzhinweis, Herkunft der Schlüssel/Dateien,
   Offline-Betrieb.

## Tests

- `tests/bundle_config.rs`: beide DLLs als Ressource, Lizenzdateien, Skript
  enthält SHA-256-Prüfung und Zielordner.
- `tests/bluray_setup.rs`: Pfadauflösung mit `APPDATA`/`PROGRAMDATA`-Wurzeln,
  Override-Priorität, Verzeichnisanlage, atomarer Schreibvorgang (alte Datei
  bleibt bei Abbruch erhalten), Größen-/Formatprüfung, `Fresh`/`Failed`-Fälle.
- `tests/keydb.rs` (erweitern): heruntergeladene Bytes werden korrekt geparst
  (kleine ZIP-/Text-Fixture), ungültige ZIPs abgelehnt.
- `tests/bluray_capability.rs` (erweitern): `aacs_dll`/`bdplus_dll` im
  App-Ordner und im FFmpeg-Ordner; fehlende DLLs senken die Stufe.
- Kein Test lädt wirklich herunter (Fixture-Bytes).

## Manuelles Prüfprotokoll

1. `scripts/fetch-bluray.ps1` ausführen → `libaacs.dll`, `libbdplus.dll`,
   Lizenzdateien liegen in `src-tauri/binaries/`.
2. Falsche SHA-256 setzen → Skript bricht vor dem Entpacken ab.
3. `scripts/fetch-keydb.ps1` ausführen → `%APPDATA%\aacs\KEYDB.cfg` vorhanden,
   Ausgabe nennt Einträge; eine vorhandene Datei wird als `.bak` gesichert.
4. Zweiter Lauf mit `-IfStaleDays 14` → „aktuell“, kein Download.
5. Netzwerk trennen und aktualisieren → verständliche Fehlermeldung, alte Datei
   bleibt nutzbar.
6. Installer bauen und `verify-bundle.ps1` prüfen → DLLs und Lizenzen liegen
   neben der Exe bzw. unter `licenses\`.

## Risiken und Alternativen

- Release-Assets können umbenannt werden. Asset-Namen fest im Skript, Fehler mit
  klarer Meldung; Update des Pins ist ein eigener Commit.
- Die Online-Datenbank ist unzuverlässig (HTTP, 503). Deshalb Spiegel, Retry,
  `-IfStaleDays`, Backup und manueller Import.
- Statt Download könnte FindVUK genutzt werden. Das bleibt dem Nutzer überlassen;
  Plattenbau liest jede vorhandene KEYDB.
- Die DLLs könnten in `System32` liegen und Vorrang haben. Der App-Ordner steht
  im `PATH` vorn; im Status wird die tatsächlich geladene Quelle angezeigt.

## Erkenntnisse für Folge-Agenten

- Das Release-Asset heißt `libaacs_libbdplus.zip` (nicht `…-$release.zip`) und
  enthält `winx86/`, `winx64/`, `winarm64/`, `LICENSE`. Die Suche muss auf
  `winx64` beschränkt werden, sonst gewinnt arm64 (PE `0xAA64`).
- Die mitgelieferte Datei heißt `keydb.cfg` (klein), das Archiv heißt
  `keydb_eng.zip`/`keydb_deu.zip`. Windows vergleicht Namen
  groß-/kleinschreibungsunabhängig.
- **Echtes KEYDB-Format:** Disc-IDs stehen als `0x<40 hex>` vor dem `=`,
  Titel oft mit `#LF`/`MOD_`-Präfix, danach `| D | Datum | M | … | U | 1-0x…`.
  `parse_keydb`/`lookup` entfernen das `0x` und vergleichen ohne Präfix;
  ohne das wären ALLE echten Einträge unlesbar. `0x`-Kleinschreibung ist egal.
- Stand 12/2026: 190.816 Einträge, 66 MB. `bluray.beandog.org/findvuk`
  antwortet mit HTTP 521; `lang=deu` derselben FindVUK-Quelle funktioniert und
  ist der bessere zweite Versuch.
- `aacs_info.exe -v` läuft auch ohne Disc und belegt, dass libaacs/libbdplus
  laden (Ausgabe „Opening -v using libaacs 0.12.0“). Es legt dabei
  `%APPDATA%\aacs\device_binding_id` an – unkritisch.
- Die PowerShell-Skripte brauchen CRLF und UTF-8 mit BOM, sonst scheitert der
  Parser an Umlauten (Windows PowerShell 5.1 liest ANSI).
- `tests/common/http.rs` liefert jetzt `Vec<u8>`-Körper; `Response::json`
  bleibt als Bequemlichkeit, `Response::bytes` für ZIPs.
- `SetupPaths::keydb_path` liefert den Override auch dann, wenn die Datei noch
  fehlt (sonst könnte der erste Download nicht dorthin schreiben);
  `target_keydb_path` ist immer beschreibbar.
