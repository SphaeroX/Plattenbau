# Task_44 – BD+-Konvertierungstabellen per Disc-ID beschaffen

## Ziel

Fehlt für eine BD+-Disc die VM (`BDSVM`) oder eine Tabelle, kann Plattenbau die
passende Konvertierungstabelle auf Knopfdruck über die FindVUK-Online-Datenbank
holen (`fv_bdplus.php?discid=…`) und unter dem Namen ablegen, den libbdplus
erwartet. Der Zustand „Tabelle vorhanden“ wird danach sofort richtig angezeigt;
ohne Tabelle bleibt die Warnung „BD+ erkannt, aber Material fehlt“ stehen.

## Hintergrund

- Heute: `bluray::bdplus::table_state(&convtab_dir)` zählt `.bin`-Dateien in
  `%APPDATA%\bdplus\convtab`; `BdPlusState::NeededButUnavailable` bewirkt je
  nach `bluray_allow_bdplus_risk` Warnung oder Abbruch. Beschaffung nur manuell
  per `scripts/fetch-bdplus.ps1` mit lokalem Archiv.
- **Live geprüft (2026-12-16)**: `GET {base}/fv_bdplus.php?discid=<40 Hex>`
  (alternativ `mediakey=<32 Hex>`, case-insensitiv) →
  - 200 `application/octet-stream`, `Content-Disposition: attachment; filename="<MediaKey>_<VolumeName>.bin"`,
    ca. 1 036 608 Bytes (Beispiel `98A87950D323B12A1D8E9D5475D90959_SIMPSONS_MOVIE_F2.bin`).
  - 400 bei falscher Länge, 404 wenn Disc-ID/Media-Key nicht in der DB oder
    keine Tabelle vorhanden, 500 bei internem Fehler.
  - Antwortgröße nicht als Konstante festnageln; libbdplus akzeptiert Tabellen
    mit 2 B bis 4 MiB (`segment_load`: `fileLen < 2 || fileLen > 0x400000`).
- **Ablage, die libbdplus tatsächlich findet** (`libbdplus 0.2.0`,
  `internal.c::_cache_scanpath`, `bdplus.c::bdplus_disc_findcachefile`):
  libbdplus scannt `%APPDATA%\bdplus\convtab` (Windows-Konfigpfad, dann
  Cache-/Systempfade). Eine Datei wird akzeptiert, wenn ihr Name mindestens
  36 Zeichen hat, die **ersten 32 Zeichen (case-insensitive) der 32-stellige
  Hex-Media-Key** sind und der Name auf `.bin` endet. Der Server liefert genau
  dieses Namensschema (`<MediaKey>_<VolumeName>.bin`) — den Dateinamen aus dem
  `Content-Disposition`-Header übernehmen, nicht selbst bilden.
- `Content000.cer`/`Unit_Key_RO.inf` liefern den Media Key nicht direkt; er
  steckt in der KEYDB (`M | 0x…`) oder kommt hier ausschließlich über den
  Server-Namen. Die Tabelle ist an den Media Key gebunden und ersetzt die VM
  (Menüs laufen weiterhin nicht; für Rips ohne Belang).
- `scripts/fetch-bdplus.ps1` und `bdplus_dir`/`convtab_dir` (`setup::SetupPaths`)
  sind vorhanden; der Download in der App fehlt bisher.
- Rechtlich gilt dasselbe wie Task_43 (Community-Daten, kein Upload, nur auf
  ausdrücklichen Klick, keine Tabellen ins Repo).

## Abhängigkeiten

- Task_42, wenn der Abruf auch für ISOs angeboten werden soll (Disc-ID aus dem
  Image). Für Ordner reicht der vorhandene `disc_id`.
- Task_43 teilt sich Suche/Client-Konfiguration (gleiche Basis-URL, gleicher
  User-Agent, gleiche Retry-/Timeout-Regeln); die kleine GET-Hilfe aus
  `fvonline.rs` (ohne Redirect-Zwang) kann mitbenutzt werden.

## Umsetzung (TDD)

1. `core/src/bluray/fvonline.rs` (aus Task_43) um
   `pub fn bdplus_url(&self, disc_id: &str) -> String` ergänzen und
   `pub fn fetch_bdplus_table(&self, disc_id: &str) -> Result<BdPlusDownload, FvError>`
   mit
   `pub struct BdPlusDownload { pub file_name: String, pub bytes: Vec<u8> }`:
   - Disc-ID prüfen (40 Hex, `0x` optional entfernen).
   - GET; 200 → `Content-Disposition` parsen (`filename="…"`/`filename=…`),
     Namen validieren: endet auf `.bin`, enthält kein Pfadtrennzeichen, kein
     `..`, Basisname = 32 Hex + `_` + Rest + `.bin`; mindestens 36 Zeichen;
     2 B ≤ len ≤ 4 MiB. 404 → eigener Fehler „keine Tabelle in der Datenbank“;
     400/5xx → Status-Fehler.
2. `core/src/bluray/bdplus.rs`:
   - `pub fn install_table(convtab_dir: &Path, download: &BdPlusDownload) -> Result<PathBuf, BdPlusError>`:
     Ordner anlegen, vorhandene Datei gleichen Namens nicht überschreiben
     (dann Erfolg mit vorhandenem Pfad melden), sonst atomar schreiben
     (`.part` + Umbenennen). Rückgabe: Zielpfad.
   - `BdPlusMaterial`/`table_state` bleiben; `table_state` zählt danach die neue
     Datei automatisch.
3. Tauri: neuer Command `bluray_bdplus_fetch(disc_id: String)` (async,
   `blocking`-Task wie die anderen Blu-ray-Commands), nutzt die Basis-URL aus
   den Einstellungen/FvOnline und `SetupPaths::convtab_dir`, gibt Meldungstext
   zurück (`Tabelle gespeichert …` / `aktualisiert` / verständlicher Fehler).
   Command in der `invoke_handler`-Liste registrieren.
4. Frontend: In der BD+-Statuskarte (Einstellungen/NewDisc, wo
   `bdplusVmState`/`bdplusTableState` stehen) einen Knopf „BD+-Tabelle holen“
   nur zeigen, wenn BD+ erkannt und Tabelle fehlt/veraltet; nach Erfolg State
   neu laden (`bluray_bdplus_state`), Hinweis einblenden. `src/lib/api.ts` +
   `types.ts` und UI-Test ergänzen.
5. Doku: `docs/bluray.md` Abschnitt BD+ um den Online-Abruf, die Ablageregel
   (Media-Key-Dateiname) und Grenzen (keine Menüs, Tabellen an Media Key
   gebunden, 404 = Disc fehlt in der DB) ergänzen; `scripts/fetch-bdplus.ps1`
   bleibt als Offline-Weg erwähnt.

## Tests

- `tests/fvonline.rs`: `fetch_bdplus_table` gegen `TestServer`:
  200 mit `Content-Disposition` → Name/Bytes; 404 → eigener Fehlertext;
  400/500 → Status; Dateiname mit Pfad (`../x.bin`, `a/b.bin`) oder falschem
  Präfix → abgelehnt; 1 Byte / >4 MiB → abgelehnt; Header ohne
  `filename` → abgelehnt.
- `tests/bdplus.rs`: `install_table` schreibt atomar, überschreibt nicht,
  legt Ordner an, `table_state` zählt danach 1; Fehler lässt Ordner leer.
- `tests/tauri_commands.rs`-Muster nicht nötig; UI-Test in
  `tests/ui/` für Knopf-Sichtbarkeit (BD+ erkannt, Tabelle fehlt) und Fehlertext.

## Manuelles Prüfprotokoll

1. BD+-Disc ohne VM/Tabellen (Ordner): Analyse meldet BD+ ohne Material →
   Knopf „BD+-Tabelle holen“ → Datei unter `%APPDATA%\bdplus\convtab\<MediaKey>_<Name>.bin`,
   Zustand wechselt auf „Tabelle vorhanden“, Analyse liest Titel ohne
   BD+-Warnung.
2. Zweiter Klick: kein neuer Download, Datei unverändert.
3. Disc, die nicht in der DB ist: verständliche Meldung, kein Retry-Sturm.
4. FFmpeg-Log (`bdplus`-Debug) zeigt „Found cached conversion table at …“.

## Risiken und Alternativen

- Tabellen sind Fremdmaterial ohne klare Lizenz → nur Nutzer-Ordner, nie Repo
  oder Installer.
- Falsche/generierte Tabellen können Bildfehler erzeugen; deshalb Dateinamen-
  und Größenprüfung sowie keine Überschreibung existierender Dateien.
- Alternative: VM (`vm0`) weiter per Skript; der Online-Weg ist die
  unkompliziertere Variante für „so gut wie DVDFab“ bei BD+.

## Quellen

- `fv_bdplus.php` (Statuscodes, Parameter): https://forum.doom9.org/showthread.php?p=1932548
- libbdplus 0.2.0 `internal.c` (`_cache_scanpath`, Namensprüfung:
  32-Hex-Media-Key + `.bin`, ≥ 36 Zeichen) und `bdplus.c`
  (`bdplus_disc_findcachefile`), `bdsvm/segment.c` (`segment_load`,
  2 B–4 MiB): https://code.videolan.org/videolan/libbdplus/-/blob/0.2.0/src/libbdplus/
- Doom9 libaacs/libbdplus-Thread (Ablage `%APPDATA%\bdplus\convtab`):
  https://forum.doom9.org/showthread.php?t=176924


## Erkenntnisse für Folge-Agenten

- `bluray::fvonline`: `BdPlusDownload { file_name, bytes }`, `bdplus_url(disc_id)` (validiert 40 Hex, `0x` optional) → `…/fv_bdplus.php?discid=<id>`, `fetch_bdplus_table(disc_id)` (200 mit `Content-Disposition: filename=…`, 404 → `NoTable` „keine Tabelle in der Datenbank“, andere → `Status`). Dateiname wird gegen das libbdplus-Schema geprüft (`valid_table_name`: ≥ 36 Zeichen, 32 Hex vorn, endet `.bin`, kein `/`, `\` oder `..`), Größe 2 B – 4 MiB. Fehlt der Header `content-disposition` oder der `filename`, ist es `BadName`.
- `bdplus::install_table(convtab_dir, file_name, bytes) -> io::Result<PathBuf>` prüft Name/Größe erneut, legt den Ordner an, schreibt `.part` + Rename; existierende Dateien gewinnen (kein Überschreiben). `table_state(bdplus_dir)` erwartet den **bdplus-Ordner** und hängt selbst `convtab` an — nicht den convtab-Pfad übergeben.
- Tauri: `bluray_bdplus_fetch(disc_id)` (async + `blocking`), in `invoke_handler` registriert; `tests/tauri_commands.rs` listet ihn jetzt mit. Frontend: `blurayBdplusFetch(discId)` in `api.ts`, Knopf „BD+-Tabelle holen“ in `NewDisc.svelte` nur bei `bdplus === "neededButUnavailable"` und bekannter Disc-ID, Meldung darunter; Test in `tests/ui/NewDiscBluray.test.ts` (Mock um `blurayBdplusFetch` ergänzt).
- `npm run format` (Prettier) formatiert auch Markdown (z. B. `AUDIT-kopierschutz.md`) — das ist gewollt, `format:check` war vorher nicht grün für neue Dateien.
- Tests: `tests/bdplus_table.rs` (4) mit `TestServer`; 2-MiB-Tabellenbytes im Speicher sind okay.
