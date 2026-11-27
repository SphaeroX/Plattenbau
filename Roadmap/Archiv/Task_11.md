# Task_11: Spurenauswahl

> ## ⚠️ PFLICHT – BEVOR DU IRGENDETWAS ANDERES TUST
>
> 1. **Lies als Allererstes die Datei `AGENTS.md` im übergeordneten Ordner `Roadmap/`** (von hier: `../AGENTS.md`) und befolge sie strikt.
> 2. **Deine allererste Aktion** ist, diese Datei in `RUN_Task_11.md` umzubenennen, um den Task als laufend zu markieren. Das passiert **noch bevor irgendein Code geschrieben** wird.

## Ziel

Vor dem Export kann der Nutzer festlegen, welche Ton- und Untertitelspuren ins Archiv kommen. Standard ist ein Sprachfilter (Deutsch + Englisch), die Standardspur wird markiert, Sprach-Tags und Kapitel werden korrekt im MKV gesetzt. So enthält das Archiv genau die gewünschten Spuren.

## Kontext & Abhängigkeiten

- **Voraussetzung:** Task_03 archiviert (Reihenfolge: Task_10 ebenfalls).
- **Relevantes Vorwissen:** Spurinformationen aus Task_02, Remux-Befehlsaufbau aus Task_03.

## Umfang

**Gehört dazu:**

- Sprachfilter-Regeln (Liste bevorzugter Sprachen, Reihenfolge = Priorität) für Ton und Untertitel getrennt.
- Regeln für Sonderfälle: Spur ohne Sprach-Tag (`und`) behalten oder verwerfen (Standard: behalten, wenn sonst keine Tonspur übrig bliebe); Audiodeskription/Kommentarspuren erkennen, soweit Metadaten das erlauben.
- Standardspur: erste Tonspur der Hauptsprache `default`; erzwungene Untertitel (`forced`) erhalten.
- GUI: pro Quelle Spurenliste mit Checkboxen, vorbelegt durch den Filter; Änderung gilt für alle Titel der Quelle, Einzeltitel überschreibbar.
- Remux-Befehlsaufbau um gezieltes `-map` und `-disposition` erweitern.

**Gehört nicht dazu:**

- Untertitel-OCR, Neukodierung von Ton (Task_12 bei Bedarf).

## Umsetzungsschritte

1. [ ] Filterlogik als reine Funktion testgetrieben implementieren.
2. [ ] Befehlsaufbau erweitern.
3. [ ] GUI-Komponente für Spurenauswahl bauen.
4. [ ] Integrationstest mit Fixture (Ton de/en/fr, Untertitel de/en) durchführen.

## Tests

Alle Tests dieses Tasks werden permanent in `tests/` im Hauptverzeichnis des Projekts abgelegt (siehe `AGENTS.md`).

- Filter: de+en aus de/en/fr; Reihenfolge nach Priorität; Fallback bei nur `und`-Spuren.
- Disposition: genau eine Default-Tonspur; Forced-Flag bleibt erhalten.
- Integrationstest: Ergebnis-MKV enthält nur erwartete Spuren mit korrekten Sprach-Tags und Kapiteln (ffprobe).
- Vitest: Checkbox-Änderung ändert die übermittelte Auswahl.

## Akzeptanzkriterien

Der Task gilt erst als fertig, wenn alle Punkte erfüllt und durch Tests oder einen konkreten Befehl belegt sind:

- [ ] Fixture mit Ton de/en/fr ergibt mit Standardfilter ein MKV mit genau de+en, de als Default (Test).
- [ ] Alle Tests grün.

## Offene Fragen / Annahmen

- Keine.

## Notizen zu diesem Task

- Prüfprotokoll: Filterlogik, Befehlsaufbau und echter Export (Ton de/en/fr + UT de/en → de+en, Deutsch als Standard, Kapitel erhalten) in `tests/tracks.rs`; Komponente in `tests/ui/TrackPicker.svelte.test.ts`. Die neue Seite „Ausgabe“ wird mit Task_12/13 im E2E-Durchklick mitgeprüft.

## Abschluss-Checkliste

Reihenfolge und Details stehen in `AGENTS.md`, Abschnitt "Abschluss- und Archivierungs-Workflow".

- [x] Alle Akzeptanzkriterien erfüllt, Tests liegen permanent in `tests/` und laufen grün
- [x] Abschnitt "Erkenntnisse für Folge-Agenten" unten ausgefüllt
- [x] Folge-Tasks und `Roadmap/README.md` geprüft und bei Bedarf angepasst
- [x] Datei ohne `RUN_` nach `Roadmap/Archiv/` verschoben

## Erkenntnisse für Folge-Agenten

- **Umgesetzt (und Abweichungen vom Plan):** `plattenbau_core::tracks`: `TrackRules{audio_langs, subtitle_langs, drop_commentary}` (Standard ger/eng, Kommentare weg; in `Settings.tracks`), `TrackSelection{audio, subtitles, default_audio, forced_subtitles}` (Stream-Indizes in Ausgabereihenfolge), `select_tracks` (Priorität nach Liste; Fallback `und`, sonst erste Spur – nie ohne Ton). `Title.tracks: Option<TrackSelection>` (`None` = alles übernehmen wie bisher). `export::stream_args(title)` (pub(crate)) baut `-map 0:v:0 -map 0:N …`, `-disposition:a:n default|0`, `-disposition:s:n forced|0`, `-metadata:s:*:n language=…`. Tauri: `apply_track_rules(titles)`. GUI: neue Seite „Ausgabe“ (`pages/Output.svelte`) mit `TrackPicker` (Änderung gilt für alle Titel der Quelle) und dem Export (von der Zuordnungsseite hierher verschoben, inkl. Kollisionswahl); Zuordnung endet mit „Weiter: Ausgabe wählen“.
- **Learnings & Stolpersteine:** Git-Bash meldet bei langen Heredocs „unexpected EOF“, führt aber vorherige Befehle der Kette **trotzdem** aus – danach immer prüfen, was schon geändert wurde (hier: Einstellungen/Command waren bereits drin). Für größere Mehrdatei-Änderungen ein Python-Skript per Write-Tool in den Scratchpad legen und ausführen.
- **Wichtige Entscheidungen und ihre Gründe:** Spurenauswahl am Titel statt am Export-Job, damit `ExportJob` stabil bleibt und Einzeltitel abweichen können. Referenz für die GUI ist der erste ausgewählte Titel (DVD-Titel einer Disc teilen das Stream-Layout).
- **Auswirkungen auf Folge-Tasks:** Task_12: Encode-Befehl nutzt `stream_args(title)`; bei MP4 `dvd_subtitle` aus der Auswahl entfernen bzw. einbrennen; Profilwahl kommt auf die Seite „Ausgabe“. Task_15: Sprachfilter in der Einstellungsseite (`Settings.tracks`).
- **Hinweise zu Tests und Befehlen:** `tests/tracks.rs`, `tests/ui/TrackPicker.svelte.test.ts`.
