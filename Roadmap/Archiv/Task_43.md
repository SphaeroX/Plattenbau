# Task_43 – KEYDB-Abgleich: reduzierte Datenbank, Delta-Sync und Lookup nach Disc-ID

## Ziel

Der KEYDB-Abgleich lädt nicht mehr bei jedem Mal die komplette 23,7-MB-Datei
(67 MB Text), sondern einmalig die reduzierte Fassung (8,6 MB ZIP, 17,1 MB
Text, nur `V`-/`U`-Felder) und danach nur noch Deltas (typisch 20–150 KB).
Die App merkt sich den Stand und fragt beim Abgleich gezielt nach Änderungen
seit diesem Stand (`deltadate`). Der Zustand „schon aktuell“ (HTTP 204) wird
als Erfolg gemeldet. Einzelne Zeilen lassen sich nach Disc-ID nachschlagen und
übernehmen; die lokale `KEYDB.cfg` bleibt die Quelle, aus der libaacs liest.

## Hintergrund

- Heute: `settings.bluray_keydb_url` = `https://fvonline-db.bplaced.net/fv_download.php?lang=eng`
  (`core/src/settings.rs`), `bluray::setup::download_keydb(http, url, stale_days, path)`
  lädt die Voll-ZIP, prüft und schreibt atomar (`install_keydb`, `.bak`,
  `MAX_KEYDB_BYTES` 512 MiB, `DOWNLOAD_TIMEOUT` 15 min). Command
  `bluray_keydb_update` in `src-tauri/src/lib.rs`.
- **Live geprüft am 2026-12-16** (Server `fvonline-db.bplaced.net`):
  - Reduziert voll: `GET /fv_download.php?reduced` → **302** mit Header
    `FVDB_ChangeDate_ISO: YYYYMMDDTHHMMSSZ`, `Location: ./export/keydb_red.zip`
    (8 595 929 B ZIP, `keydb.cfg` 17 116 909 B, 192 167 Zeilen).
    Der Header steht **nur** auf der 302-Antwort, nicht auf dem Ziel.
  - Reduziertes Delta: `GET /fv_download.php?reduced&deltadate=<YYYYMMDDTHHMMSSZ>`
    → **200** ZIP mit Eintrag `keydb_delta_reduced.cfg` (Beispiel: 101 916 B,
    1 143 Zeilen; Zeilen sind mit dem Vollstand identisch und werden per
    Disc-ID ersetzt/angehängt). Aktueller Stand → **204 No Content**.
    Falsches Datumsformat → 400 bzw. 500; reines Datum (`20261201`) geht auch.
  - Fallstrick: Der Server liefert bei Delta-Anfragen manchmal die Volldatei
    (`keydb.cfg`). Erkennung deshalb am ZIP-Eintragsnamen (`delta` im Namen),
    nicht an der Anfrage.
  - Kein automatisches Redirect-Folgen: sonst geht `FVDB_ChangeDate_ISO` verloren.
  - `https` funktioniert aktuell (302 → 200); der Betreiber nennt `http` als
    eigentlichen Weg. Beides zulassen, Default bleibt die vorhandene Setting-URL.
  - **Es gibt keinen öffentlichen „nur Disc-ID → VUK“-Endpunkt.** Probiert und
    404/ignoriert: `fv_query.php`, `fv_discid.php`, `fv_lookup.php`,
    `fv_download.php?discid=…` (fällt auf Voll-Download zurück). Lookup heißt
    daher: lokale (reduzierte) Datenbank durchsuchen.
  - Der einzige echte Per-Disc-Endpunkt ist `fv_bdplus.php?discid=` (→ Task_44).
- Format der Zeilen: `0x<DISCID> = <Name> | D | <Datum> | M | 0x<MK> | I | 0x<VID>
  | V | 0x<VUK> | U | 1-0x<UK> ; MKBv76/BEE/FindVUK 1.74 - VolumeSize: …`.
  Reduziert: `0x<ID> = ? | V | 0x<VUK>` oder `0x<ID> = ? | U | 1-0x<UK>`.
  Disc-ID = 40 Hex (SHA-1 über `AACS/Unit_Key_RO.inf`), Hexwerte mit `0x`.
  libaacs akzeptiert die reduzierte Zeile (die DB liefert sie selbst so).
- Recht/praktisch (nicht als Rechtsberatung): die DB hat keine Lizenz/ToS; das
  Kodi-Addon des Betreibers (Unlicense) trägt einen Legal-Notice-Text;
  §95a UrhG verbietet Umgehung ohne Zustimmung des Rechtsinhabers. Also: nur
  Abruf auf Nutzerwunsch, kein Upload (`fv_upload.php`) einbauen, keine Keys
  ins Repo/Tests/Logs, Opt-in-Hinweis in der UI, keine Weiterverbreitung der
  Daten. Anbieter-Daten nicht in den Cache von Metadaten legen.

## Abhängigkeiten

- keine (nutzt `reqwest` blocking, `zip`, `serde_json`; `setup::SetupPaths`,
  `setup::install_keydb`).
- Task_42 (ISO-Preflight) profitiert vom schnelleren Lookup, ist aber nicht
  Voraussetzung.

## Umsetzung (TDD)

1. Neues Modul `core/src/bluray/fvonline.rs`:
   - `pub const DEFAULT_BASE: &str = "https://fvonline-db.bplaced.net";`
   - `pub struct FvOnline { base: String, client: reqwest::blocking::Client }`
     mit `pub fn new(base: &str) -> Self`: eigener Client mit
     `.redirect(reqwest::redirect::Policy::none())`, Timeout 120 s,
     User-Agent „Plattenbau“ (Version aus `env!("CARGO_PKG_VERSION")`).
   - `pub enum Fetch { UpToDate { change_date: Option<String> }, Delta { change_date: String, keydb: String }, Full { change_date: Option<String>, keydb: String } }`
     und `pub struct FvError` (`thiserror`): `Http(String)`, `Status(u16)`,
     `Malformed(String)`, `Zip(String)`, `TooLarge`.
   - `pub fn url(&self, since: Option<&str>) -> String` →
     `{base}/fv_download.php?reduced` bzw. `…?reduced&deltadate={since}`.
   - `pub fn fetch(&self, since: Option<&str>) -> Result<Fetch, FvError>`:
     1. GET ohne Redirect-Folgen. 204 → `UpToDate`. 200 → Body. 301/302/307 →
        Header `FVDB_ChangeDate_ISO` lesen, mit `^\d{8}T\d{6}Z$` validieren
        (sonst `Malformed`), `Location` absolut gegen die Anfrage-URL auflösen,
        einmal GET. Andere Status → `Status(code)`.
     2. Body ist ZIP (Magic `PK`): Einträge über die vorhandene `zip`-Crate
        lesen (Größenlimit 512 MiB). Eintragsname mit `delta` → `Delta`, sonst
        `Full` (mit `keydb.cfg`). Kein passender Eintrag → `Zip`.
     3. `change_date` ist der validierte Header-Wert; fehlt er bei 200, bleibt
        `None` und der Sync ist weiter möglich (dann kein Delta-Tracking).
   - `pub fn validate_change_date(s: &str) -> bool` und
     `pub fn merge_delta(existing: &str, delta: &str) -> String`:
     Zeilen nach Disc-ID (erstes Token vor `=`, case-insensitive, `0x` optional)
     indexieren; Delta-Zeilen ersetzen bestehende Zeilen derselben ID, neue
     werden hinten angehängt; Kommentare/Header des Bestands bleiben; keine
     doppelten IDs; Ergebnis endet mit Zeilenumbruch.
   - `pub fn lookup_line(text: &str, disc_id: &str) -> Option<String>`:
     validiert 40 Hex, sucht case-insensitive, liefert die komplette Zeile.
   - `pub struct FvState { pub change_date: Option<String> }` (serde, tolerant;
     kaputte Datei = `None`).
2. `core/src/bluray/setup.rs`:
   - `pub enum KeydbUpdate { Updated { entries: u64, delta: bool }, Fresh { age_days: u64 }, UpToDate, Failed(String) }`
     (neue Variante `UpToDate`; `Updated` bekommt `delta` — bestehende Aufrufer
     und Tests anpassen, nicht abschwächen).
   - `pub fn sync_keydb_reduced(fv: &FvOnline, state: &mut FvState, path: &Path) -> KeydbUpdate`:
     Cache-Datei `fvonline_reduced.cfg` neben dem State; wenn kein Cache →
     `fetch(None)` (Full) und Cache schreiben; sonst `fetch(state.change_date)`;
     bei `UpToDate` nichts schreiben; bei `Delta` `merge_delta` auf Cache,
     bei `Full` Cache ersetzen. Cache-Zeilen in die echte KEYDB mergen
     (bestehende KEYDB lesen, `merge_delta(keydb_text, cache_text)`, atomar
     über `install_keydb`), Backup bleibt.
   - Bestehenden `download_keydb` (Voll-URL) als Rückfall behalten, wenn der
     Nutzer die URL in den Einstellungen geändert hat (nicht die Default-URL
     ist) — sonst neuen Sync nutzen.
3. Ablage: State `fvonline.json` im App-Datenordner neben `settings.json`
   (Pfad kommt wie bei den Einstellungen aus der Tauri-Schicht; im Core als
   `Path`-Parameter, keine hartkodierten `%APPDATA%`-Pfade).
4. Tauri/Frontend: `bluray_keydb_update` nutzt den neuen Sync, gibt die Meldung
   „aktualisiert (N Einträge, Delta)“ / „schon aktuell“ / Fehlertext zurück.
   Settings-Karte: Default-URL bleibt, Label „Schlüsseldatenbank (reduziert,
   Delta)“; Hinweis auf Rechtslage/Opt-in kurz, ohne neue Seite.
5. Doku: `docs/bluray.md` Abschnitt KEYDB/FindVUK um reduzierte Variante,
   Delta-Parameter, 204, Header, „kein Per-Disc-Lookup“ ergänzen;
   `docs/architecture.md` Modul-Liste um `bluray::fvonline`.

## Tests

- `tests/fvonline.rs` (neu, `mod common; use common::http::TestServer`):
  - 302 mit `FVDB_ChangeDate_ISO` + `Location: ./export/keydb_red.zip` → zweite
    Anfrage am `/export/keydb_red.zip`, `Fetch::Full` mit Datum; Request-Log
    prüft, dass der erste Request `reduced` und der zweite die aufgelöste URL ist.
  - 200 ZIP mit `keydb_delta_reduced.cfg` → `Fetch::Delta`; ohne Header →
    `change_date = None`.
  - Delta-Anfrage liefert ZIP mit `keydb.cfg` → `Fetch::Full` (Erkennung am
    Namen); 204 → `UpToDate`; 500/404 → `Status`; kaputte ZIP → `Zip`;
    ungültiger Datumsparameter im eigenen Request (nie gesendet? doch: Test,
    dass `since` unverändert durchgereicht und vorher mit `validate_change_date`
    geprüft wird).
  - `merge_delta`: bestehende ID wird ersetzt, neue angehängt, `0x`-Schreibweise
    case-insensitiv, Kommentarzeilen bleiben, keine Duplikate, Ergebnis endet
    mit `\n`.
  - `lookup_line`: 40-Hex-Validierung, `0x` optional, case-insensitiv,
    unvollständige ID → `None`.
- `tests/bluray_setup.rs`: Sync mit Fake-`FvOnline`-Antworten (State leer →
  Full → Cache/State geschrieben → Delta → KEYDB gemerged → 204 → keine
  Schreibvorgänge, `.bak` bleibt); kaputter State → Full; bestehender
  Voll-URL-Fallback bleibt.
- `tests/keydb.rs`: unverändert grün (Parser-Tests).

## Manuelles Prüfprotokoll

1. Frischer App-Datenordner: „Schlüsseldatenbank aktualisieren“ → ein Download
   der reduzierten ZIP (~8,6 MB), Einträgezahl plausibel (~190 000),
   `%APPDATA%\aacs\KEYDB.cfg` vorhanden, `.bak` nach zweitem Lauf.
2. Zweiter Klick am selben Tag → „schon aktuell“ (204) in unter einer Sekunde.
3. Nach einigen Tagen → Delta (wenige 100 KB), Einträge wachsen, keine
   Duplikat-IDs (`sort | uniq -d` auf die Disc-ID-Spalte).
4. Bestehende große KEYDB (VLC/MakeMKV-Nutzer) bleibt erhalten, Zeilen werden
   ergänzt/ersetzt, nicht gekürzt (Zeilenzahl vorher/nachher notieren).
5. Netz aus → verständliche Fehlermeldung, alte KEYDB bleibt benutzbar.

## Risiken und Alternativen

- Server ist langsam und liefert häufig 503 → Retry mit Backoff (3 Versuche),
  großzügiger Timeout, nur ein Sync gleichzeitig.
- Kein Upload und kein Weiterverteilen der DB; keine Keys in Logs/Tests
  (Fixtures mit Fake-IDs und Fake-Keys, die nicht 32 Hex lang sind bzw. klar
  als Testdaten markiert).
- Ein eigener Proxy-Dienst wäre möglich, wird aber nicht gebaut (kein Dienst
  hosten, keine fremden Keys weitergeben).
- `fv_download.php?deltadate=` ohne `reduced` liefert die große Variante —
  nicht verwenden.

## Quellen

- Startseite/Downloads: http://fvonline-db.bplaced.net/
- Reduziert: http://fvonline-db.bplaced.net/fv_download.php?reduced (302 → /export/keydb_red.zip)
- Delta: http://fvonline-db.bplaced.net/fv_download.php?reduced&deltadate=20261214T235959Z
- FindVUK-Thread (Ablauf, Delta, 204/302, 503): https://forum.doom9.org/showthread.php?t=172472
- Kodi-Addon des Betreibers (NoRedirect, Delta/204-Behandlung):
  https://codeberg.org/bluray_nalor/findvuk_kodi_addon
- libaacs KEYDB-Format: https://code.videolan.org/videolan/libaacs/-/blob/master/KEYDB.cfg
- §95a UrhG: https://www.gesetze-im-internet.de/urhg/__95a.html


## Erkenntnisse für Folge-Agenten

- Neues Modul `bluray::fvonline`: `FvOnline::new(base)` (eigener reqwest-Client, `.redirect(Policy::none())`, 120 s Timeout, User-Agent „Plattenbau/<version>“), `url(since)` → `…/fv_download.php?reduced[&deltadate=…]`, `fetch(since)` → `Fetch::{UpToDate,Delta,Full}` mit `change_date: Option<String>`. Der Header `FVDB_ChangeDate_ISO` wird auf jeder Antwort geprüft (vorhanden, aber ungültig → `Malformed`); 301/302/303/307/308 werden **einmal** von Hand gefolgt (`reqwest::Url::join`), 204 → `UpToDate`, alles andere → `Status(code)`. Ein ungültiges `since` wird nie gesendet (Filter in `url`). Nicht-ZIP-Antworten mit 200 → `Zip`-Fehler.
- ZIP-Erkennung über den Eintragsnamen (`*delta*` → `Delta`, sonst `Full`), Lesen mit `zip` 4 (`ZipArchive::by_index`, `file.name()` ist `&str`, `file.by_ref().take(MAX+1)`), Größengrenze 512 MiB. `KeydbUpdate`/`download_keydb` sind unverändert für abweichende URLs.
- `merge_delta(existing, delta)` ersetzt/ergänzt Zeilen per Disc-ID (40 Hex, `0x` optional, lowercase); Kommentare werden nicht aus dem Delta übernommen, Duplikate entstehen nicht. `lookup_line` validiert die ID (40 Hex) und liefert die ganze Zeile. `validate_change_date` prüft `YYYYMMDDTHHMMSSZ`.
- `setup::FvSync { Updated { entries, delta }, UpToDate, Failed(String) }` und `sync_keydb_reduced(fv, &mut state, state_path, cache_path, keydb_path)`: Cache `fvonline_reduced.cfg`, Zustand `fvonline.json` (im App-Datenordner neben `settings.json`), Merge in die echte KEYDB über `install_keydb` (Backup `<pfad>.bak`, `.part`). Kaputter/fehlender Zustand → Voll-Abruf.
- Tauri: `bluray_keydb_update` nimmt den Reduced-Delta-Weg, wenn die eingestellte URL `fvonline-db.bplaced.net` enthält; `MetaState::data_dir()` (Elternordner der settings.json) wurde ergänzt. **Stolperstein:** `tauri::State` darf nicht in den `blocking(move || …)`-Closure wandern (E0521) — `data_dir` vorher holen und die `PathBuf` moven.
- Tests: `tests/fvonline.rs` (5): TestServer mit 302+Header, Delta-/Voll-Erkennung, 204/500/Nicht-ZIP, Merge/Lookup, Sync mit Cache/State/KEYDB (2 Einträge, `.bak`).
