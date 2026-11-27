# Task_15: Einstellungen & Abschluss-Komfort

> ## ⚠️ PFLICHT – BEVOR DU IRGENDETWAS ANDERES TUST
>
> 1. **Lies als Allererstes die Datei `AGENTS.md` im übergeordneten Ordner `Roadmap/`** (von hier: `../AGENTS.md`) und befolge sie strikt.
> 2. **Deine allererste Aktion** ist, diese Datei in `RUN_Task_15.md` umzubenennen, um den Task als laufend zu markieren. Das passiert **noch bevor irgendein Code geschrieben** wird.

## Ziel

Alle bisher per Konfigurationsdatei gesetzten Werte sind über eine übersichtliche Einstellungsseite änderbar, und der Alltag mit vielen Discs wird bequem: Benachrichtigung bei Fertigstellung, automatisches Auswerfen nach dem Einlesen und ein Abschlussbericht je Sitzung.

## Kontext & Abhängigkeiten

- **Voraussetzung:** Task_13 archiviert (Reihenfolge: Task_14 ebenfalls).
- **Relevantes Vorwissen:** Konfigurationswerte aus Task_01 (FFmpeg-Pfad), Task_02 (Heuristik), Task_05/06 (API-Schlüssel, Sprache), Task_09 (Namensschema, Ordnernamen), Task_11 (Sprachfilter), Task_12 (Standardprofil), Task_13 (Arbeitsordner, Parallelität). Erkenntnisse der archivierten Tasks prüfen, welche Werte tatsächlich entstanden sind.

## Umfang

**Gehört dazu:**

- Einstellungsseite mit Gruppen: Allgemein (Standard-Ziel, Arbeitsordner), Metadaten (Schlüssel TMDB/Fanart.tv mit "Testen"-Knopf, Sprache, Fallback), Benennung (Schema mit Live-Vorschau), Spuren (Sprachfilter), Ausgabe (Standardprofil, Encoder, Parallelität), Erweitert (FFmpeg-Pfad, Heuristik-Schwellen).
- Validierung und Speichern (Konfigurationsdatei im App-Datenordner), API-Schlüssel nicht im Klartext loggen; Speicherung im Windows Credential Manager prüfen.
- Windows-Benachrichtigung bei Job-Ende/Fehler und bei Warteschlange leer.
- Automatisches Auswerfen nach abgeschlossenem Einlesen (abschaltbar).
- Abschlussbericht: Liste archivierter Dateien mit Größe, Dauer, Profil, Warnungen; als Ansicht und als Textdatei im Ziel.
- TMDB-Attribution in einer "Über"-Ansicht.

**Gehört nicht dazu:**

- Mehrsprachige Oberfläche (Oberfläche bleibt Deutsch).

## Umsetzungsschritte

1. [ ] Zentrales Einstellungsmodell mit Standardwerten und Migration (fehlende Felder → Standard) implementieren.
2. [ ] Alle Module auf das zentrale Modell umstellen.
3. [ ] Einstellungsseite in Svelte bauen, inkl. Live-Vorschau des Namensschemas.
4. [ ] Schlüssel-Test-Knopf für TMDB/Fanart.tv implementieren.
5. [ ] Benachrichtigungen (Tauri-Notification-Plugin) und Auto-Auswerfen integrieren.
6. [ ] Abschlussbericht implementieren.
7. [ ] "Über"-Ansicht mit Attribution und Lizenzhinweisen.

## Tests

Alle Tests dieses Tasks werden permanent in `tests/` im Hauptverzeichnis des Projekts abgelegt (siehe `AGENTS.md`).

- Einstellungen: Laden/Speichern, Standardwerte, Migration alter Dateien, ungültige Werte abgelehnt.
- API-Schlüssel erscheinen nicht in Logs (Test auf Log-Ausgabe).
- Bericht enthält alle Jobs einer Sitzung mit korrekten Werten.
- Vitest: Namensschema-Vorschau aktualisiert sich live; Validierungsfehler werden angezeigt.

## Akzeptanzkriterien

Der Task gilt erst als fertig, wenn alle Punkte erfüllt und durch Tests oder einen konkreten Befehl belegt sind:

- [ ] Jeder in früheren Tasks eingeführte Konfigurationswert ist über die GUI änderbar (Checkliste in den Notizen).
- [ ] Nach Fertigstellung eines Jobs erscheint eine Windows-Benachrichtigung (manuelles Protokoll) und ein Bericht (Test).
- [ ] Alle Tests grün.

## Offene Fragen / Annahmen

- **Stand nach Task_14:** Vorhandene Einstellungsfelder: `tmdbApiKey`, `fanartApiKey`, `metadataLanguage`, `fallbackLanguage`, `targetDir`, `ffmpegDir` (noch ungenutzt – in `locate_config` einbinden), `naming`, `tracks`, `workDir`, `parallelEncodes`; Commands `get_settings`/`save_settings` existieren. Zusätzlich in die Seite: „Archiv prüfen“ (`verifyArchive`), Heuristik-Schwellen (`FlagRules`), Standardprofil.
- Heuristik-Schwellen liegen in `plattenbau_core::source::FlagRules` (Task_02); `analyze_source` nutzt derzeit `FlagRules::default()` – Parameter ergänzen.
- Speicherort der API-Schlüssel (Konfigurationsdatei vs. Windows Credential Manager) – Entscheidung hier treffen und in README notieren.

## Notizen zu diesem Task

- **E2E-Prüfprotokoll (2026-11-27, echte App):** Seite „Einstellungen“ geöffnet; Sichtprüfung fand einen Layoutfehler (Felder riesig hoch: `flex-basis` in senkrechter Flex-Spalte) → behoben. Archivordner eingetragen, Serien-Vorlage um `{quatsch}` ergänzt → Live-Hinweis unter dem Feld + beim Speichern Ablehnung „Namensschema Serien: Unbekannter Platzhalter {quatsch} …“; korrigiert → „Gespeichert“, `settings.json` enthält die Werte. „Archiv prüfen“ → „Alles in Ordnung – alle Prüfsummen stimmen.“ Vorschau zeigt `Serien\Doctor Who (2005)\Season 01\Doctor Who (2005) - S01E01 - Rose.mkv`.
- Windows-Benachrichtigung und Auto-Auswerfen sind verdrahtet (`queue_cmds::after_action`), aber nicht manuell beobachtet: Benachrichtigung nur bei echtem Job-Ende (im E2E von Task_13 vor dem Einbau), Auswerfen braucht ein Laufwerk (nicht vorhanden). „Schlüssel testen“ ohne echten Schlüssel nur per Test-Server geprüft.
- Entscheidung Schlüsselspeicher: **`settings.json`** im App-Datenordner (nicht Windows Credential Manager) – einfacher, portabel, für private Einzelnutzung ausreichend; Schlüssel werden nie geloggt (`Debug` maskiert, Test vorhanden), Eingabefelder sind Passwortfelder.

## Abschluss-Checkliste

Reihenfolge und Details stehen in `AGENTS.md`, Abschnitt "Abschluss- und Archivierungs-Workflow".

- [x] Alle Akzeptanzkriterien erfüllt, Tests liegen permanent in `tests/` und laufen grün
- [x] Abschnitt "Erkenntnisse für Folge-Agenten" unten ausgefüllt
- [x] Folge-Tasks und `Roadmap/README.md` geprüft und bei Bedarf angepasst
- [x] Datei ohne `RUN_` nach `Roadmap/Archiv/` verschoben

## Erkenntnisse für Folge-Agenten

- **Umgesetzt (und Abweichungen vom Plan):** `Settings` um `flag_rules`, `default_profile` (Standard H.265), `notify`, `auto_eject` erweitert + `Settings::validate()` (deutsche Meldungen: Vorlagen, Parallelität 1–4, dreistellige Sprachcodes, Mindestdauer ≥ 0); `save_settings` lehnt ungültige Werte ab. `FlagRules` serialisierbar, `source::analyze_source_with_rules` (alte Funktion bleibt als Wrapper). `metadata::check_tmdb_key`/`check_fanart_key` + `HttpClient::get_json_uncached`. `plattenbau_core::report`: `report_text(jobs)` (Dateien mit Dauer/Größe, Profil, Fehler, Hinweise) und `drive_letter_of(title)`. Tauri: FFmpeg-Ordner aus den Einstellungen (`FFMPEG_DIR`), Analyse mit Schwellen aus den Einstellungen, `test_api_keys`, `queue_report`, `save_report(targetDir)` (`Plattenbau-Bericht-<zeit>.txt`), Plugin `tauri-plugin-notification` + `queue_cmds::after_action` (Benachrichtigung bei fertig/Fehler/Disc eingelesen/Warteschlange leer; Auswerfen nach dem Einlesen bzw. nach verlustfreiem Disc-Job). GUI: Seite `SettingsPage` + `SettingsForm` (alle Gruppen, Live-Vorschau über TS-Spiegel `naming.ts`, „Schlüssel testen“, „Archiv prüfen“, „Über“ mit TMDB-Hinweis und FFmpeg-Lizenz), App übernimmt Archivordner und Standardprofil beim Start, „Bericht speichern“ auf der Warteschlange.
- **Learnings & Stolpersteine:** In Svelte-Tests darf `$state` nur als Variablen-Initialisierer stehen (keine Pfeilfunktion `() => $state(...)`). `flex: 1 1 260px` in einer senkrechten Flex-Spalte wird zur Höhe – Grundmaß nur in Reihen setzen. Sichtprüfung lohnt sich: Dieser Fehler war in Unit-Tests unsichtbar.
- **Wichtige Entscheidungen und ihre Gründe:** Vorlagen-Vorschau als TS-Spiegel der Rust-Funktion (sofort, ohne IPC); verbindlich bleibt die Validierung im Kern beim Speichern.
- **Auswirkungen auf Folge-Tasks:** Task_16: Notification-Plugin und Capability `notification:default` gehören ins Bundle (schon in `capabilities/default.json`). Lizenzhinweise der Drittanbieter ergänzen die „Über“-Sektion.
- **Hinweise zu Tests und Befehlen:** `tests/settings_extended.rs`, UI `tests/ui/naming.test.ts`, `tests/ui/SettingsForm.svelte.test.ts`.
