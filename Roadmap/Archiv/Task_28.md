# Task_28 – Blu-ray-Prüfmatrix, Diagnose und Kurzhinweis

## Ziel

Blu-ray-Unterstützung wird belegbar: eine dokumentierte Prüfmatrix für echte
Discs, ein anonymisierbarer Diagnosebericht für Fehlermeldungen und ein kurzer
Hinweis in der App, dass hier eigene Discs legal privat kopiert werden – wie mit
DVDFab. Ohne diese Belege gilt der Ausbau nicht als abgeschlossen.

## Hintergrund

- Der Entwicklungsrechner hat kein Blu-ray-Laufwerk. Automatische Tests können
  nur Parser, Befehle, Fehlerklassen und Fähigkeiten prüfen, keine echten Discs.
- „Läuft bei mir“ reicht nicht: Abdeckung schwankt je nach KEYDB, BD+-Material,
  Laufwerk und Verschleierung. Eine Matrix macht das sichtbar.
- Supportfälle brauchen Fakten: FFmpeg-Version, Protokolle, DLL-Hashes,
  KEYDB-Alter, Laufwerksmodell/Firmware, MKB, Disc-ID, BD+-Marker. Schlüssel
  selbst dürfen nicht im Bericht landen.
- Es geht um legale Privatkopien eigener Discs – dieselbe Praxis wie DVDFab.
  Die App sagt das kurz und unaufgeregt, ohne Rechtsgrundlagen-Vortrag.

## Abhängigkeiten

- Task_20–27 (alle Blu-ray-Bausteine).
- Sinnvoll erst nach Task_26 (GUI-Anbindung).

## Umsetzung (TDD)

1. `docs/bluray-verification.md` mit:
   - Gerät/Drive (Modell, Firmware, Anschluss), Windows-Version, Plattenbau-
     Version, FFmpeg-Version.
   - Disc-Kategorien: AACS mit VUK, AACS ohne VUK, BD+, verschleiert, Serie,
     Film, UHD, unverschlüsselt, DVD-Strukturschutz.
   - Spalten: MKB, Disc-ID, BD+, Verschleierung, Ergebnis (Titel/Export), Bildprüfung
     (erste 2 Minuten), Laufzeitabweichung, Bemerkungen.
   - Mindestumfang: 20 eigene Discs, davon mindestens 3 BD+ und 3 verschleiert.
   - Abnahmekriterien: kein stiller Bildfehler; bekannte Schlüssel führen in
     ≥ 90 % zu lesbaren Titeln; verschleierte Discs in 100 % manuell korrekt;
     jeder Fehlschlag mit verständlicher Meldung.
2. `bluray::diagnostics` (Core, rein):
   - `Diagnostics { app, os, ffmpeg, dlls, keydb, bdplus, disc, structural, notes }`.
   - DLLs mit SHA-256 und Dateigröße; KEYDB mit Pfad/Anzahl/Alter (keine
     Schlüssel); Laufwerk über injizierte Werte (Trait/Konstruktor), Disc-Daten
     aus `inspect`, DVD-Strukturschutz aus `SourceAnalysis.structural_protection`.
   - `to_text(anonymize: bool)`: ersetzt `%USERPROFILE%`/Benutzernamen durch
     `%USER%`, kürzt Pfade auf relative Angaben, lässt Disc-IDs stehen.
   - `redact_check`: Test, dass kein 32-Hex-Schlüssel im Text auftaucht.
3. Command `bluray_diagnostics(anonymize)` und Knopf „Diagnose kopieren“ in
   `BlurayStatus` (Task_26-Muster). Ergebnis in die Zwischenablage, zusätzlich
   Datei `<AppData>/diagnostics.txt`.
4. `scripts/bluray-diagnostics.ps1`: sammelt dieselben Fakten für Fälle, in
   denen die App nicht startet (FFmpeg `-protocols`, `Get-FileHash`, KEYDB-Zähler
   per Regex, `Win32_CDROMDrive`, optional `makemkvcon --version`), gibt
   anonymisierten Text aus. Prüft nur, startet nichts Entschlüsselndes.
5. Kurzhinweis (keine Rechtsgrundlagen):
   - `README.md`, `docs/project-brief.md`, `docs/conventions.md` und
     `docs/bluray.md`: legale Privatkopie eigener Discs, wie bei DVDFab;
     KEYDB/BD+-Material von Dritten; keine Rechtsberatung.
   - In der App ein einmaliger, wegklickbarer Hinweis (Settings-Flag
     `bluray_legal_ack`), keine Modal-Flut.
6. `Roadmap/README.md`: Blu-ray ist kein Nicht-Ziel mehr; Abdeckung und offene
   Prüfungen verlinken.

## Tests

- `tests/bluray_diagnostics.rs`: Aufbau, Anonymisierung (Benutzername, Pfade),
  keine Schlüssel im Text, Disc-ID bleibt, leere/massive KEYDB, fehlende
  Laufwerksdaten, Textstabilität.
- `tests/bundle_config.rs`: Diagnoseskript vorhanden, nutzt `-protocols`,
  `Get-FileHash`, `Win32_CDROMDrive`, enthält keinen Schlüssel-Parser.
- `tests/ui/BlurayStatus.test.ts`: „Diagnose kopieren“ ruft Command und zeigt
  Rückmeldung.
- `tests/settings.rs`: `bluray_legal_ack` wird gespeichert/geladen, ohne
  Auswirkungen auf andere Felder.

## Manuelles Prüfprotokoll

1. Matrix mit 20 Discs ausfüllen, jede Zeile mit Sichtprüfung der ersten zwei
   Minuten.
2. Diagnose in der App erzeugen → kein 32-Hex-Schlüssel enthalten, Disc-ID und
   Versionen schon.
3. Skript in einer frischen PowerShell starten → gleiche Kernaussagen,
   anonymisiert.
4. Blu-ray ohne Laufwerk im Gerät → Diagnose nennt „kein optisches Laufwerk“,
   kein Absturz.
5. Kurzhinweis erscheint einmal, bleibt nach „OK“ weg, lässt sich in den
   Einstellungen erneut zeigen.
6. README/Doku gegenlesen: keine Vollmundigkeit, klare Grenzen.

## Risiken und Alternativen

- 20 Discs sind eine Stichprobe, kein Beweis. Die Matrix wird fortgeschrieben.
- Anonymisierung kann Pfade übersehen. Deshalb zusätzlich manuelle Kontrolle vor
  dem Teilen und ein Hinweis im Bericht.
- KEYDB-Zähler per Regex kann bei kaputter Datei abweichen; das ist ein
  Diagnosewert, kein Abnahmekriterium.
- Alternative: Telemetrie. Verworfen, lokal bleibt einfacher.

## Erkenntnisse für Folge-Agenten

- `DiagnosticInput` hält seine Pfade **besessen** (`PathBuf`/`String`/`Vec`). Mit
  geliehenen Pfaden scheitert der Testhelfer an `E0515`, weil `root.join(..)`
  temporär ist. Die Übernahme in `src-tauri` ist dadurch ein `clone()` mehr wert.
- `to_text` bekommt den gemeinsamen Pfadanfang über `common_base` (tiefster
  gemeinsamer Ordner aller gemeldeten Pfade) und ersetzt ihn durch `%ROOT%`,
  danach `%APPDATA%`/`%USER%`. Reihenfolge beachten: erst `%APPDATA%`/`%USER%`,
  dann `%ROOT%`, sonst bleibt der Rest der Pfade stehen. Ein `Benutzerprofil:`-Feld
  sorgt dafür, dass `%USER%` überhaupt im Text vorkommt.
- Der Schlüssel-Schutz ist ein Test über 32-Hex-Tokens. Neue Berichtsfelder
  dürfen deshalb keine 32-stelligen Hex-Werte aufnehmen (Disc-ID hat 40).
- Der PowerShell-Bericht liest `ffmpeg*.exe`, nicht `ffmpeg.exe`: das Sidecar
  heißt `ffmpeg-x86_64-pc-windows-msvc.exe`. `-protocols` meldet hier
  `bluray: ja`, `dvdvideo: nein` (gyan.dev-Build nutzt `dvdvideo` doch nur im
  vollen Build; nicht als Abnahmekriterium nehmen).
- Lokal lief das Skript ohne Laufwerk und ohne MakeMKV durch: `kein optisches
  Laufwerk`, `MakeMKV: nicht im PATH`, KEYDB-Zähler korrekt, DLL-Hashes
  stimmen mit den ausgelieferten Dateien überein.
- Der Einmal-Hinweis hängt an `bluray_legal_ack` und wird in `NewDisc` geladen;
  UI-Tests brauchen `getSettings`/`saveSettings` im API-Mock, sonst wirft der
  `onMount`.
- `bluray_diagnostics` schreibt `%APPDATA%\diagnostics.txt` zusätzlich zur
  Zwischenablage; der Test mockt nur die Rückgabe, nicht die Zwischenablage.
- Die Matrix in `docs/bluray-verification.md` ist bewusst leer. Sie wird nur
  durch echte Discs gefüllt; kein Agent darf sie mit erfundenen Zeilen füllen.
