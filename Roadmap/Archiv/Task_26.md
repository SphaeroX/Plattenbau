# Task_26 – Blu-ray-Oberfläche: Status, Playlist-Wahl, Warnungen

## Ziel

Der Blu-ray-Zustand ist verständlich sichtbar, bevor und während eine Disc
verarbeitet wird: Fähigkeitsstufe, KEYDB-Alter und -Aktualisierung, BD+-Zustand,
Playlist-Wahl bei Verschleierung und klare Handlungshinweise. Die Oberfläche
versteckt Grenzen nicht und blockiert Exporte nur, wenn sie sicher scheitern.

## Hintergrund

- Core und Commands liefern ab Task_20–25 Fähigkeiten, Warnungen,
  `unreadable`-Einträge, Disc-ID, BD+- und Verschleierungszustand.
- `NewDisc.svelte` spricht noch von „DVD-Ordner“ und kennt nur `VIDEO_TS`-Denken;
  `TitleTable.svelte` zeigt nur DVD-Titel.
- `FfmpegStatus.svelte` ist das Muster für eine Statuskarte; die
  Design-Tokens stehen in `docs/design.md`.
- Ein Export ohne libaacs/KEYDB soll mit Begründung statt mit einem
  FFmpeg-Fehler enden.

## Abhängigkeiten

- Task_20 (Status/Command), Task_23 (Titelzustände), Task_24 (BD+), Task_25
  (Playlist-Wahl/Override). Command `bluray_keydb_update` existiert samt
  `bluray::setup` seit Task_22 und wird hier nur verdrahtet.

## Umsetzung (TDD)

1. `src/lib/types.ts`: `BlurayStatus`, `BlurayLevel`, `BdPlusState`,
   `Title.bdplusRisk`, `needsKey`, `Title.obfuscation`
   (`confirmed`/`suspected`/`alternative`), `Title.bluray` samt
   `segments`/`obfuscated`, `analysis.obfuscation`
   (`{groupSize, source, playlist, warning}`; Quelle `override`/`discInf`/
   `bdjHint`/`heuristic`); API-Wrapper `blurayStatus`, `blurayKeydbUpdate`,
   `blurayBdplusState`, `bluraySetPlaylist(discId, playlist)` in `api.ts`.
2. Neue Komponente `BlurayStatus.svelte` (Karte in den Einstellungen):
   - Stufe als Chip mit Klartext („keine“, „nur Metadaten“, „AACS“, „AACS+BD+“,
     „vollständig“).
   - KEYDB: Pfad, Anzahl Einträge/mit VUK, Alter, Knopf „Aktualisieren“ mit
     Fortschritt/Fehler; vorhandene Fremd-KEYDB wird als solche angezeigt.
   - BD+: Zustand, Anzahl Tabellen, VM bereit; Hinweis, wo Material hingehört.
   - Fehlende DLLs: konkrete Beschaffungshinweise, keine Ausgabe von Schlüsseln.
   - Wiederverwendung der `chip`/`alert`-Styles aus `FfmpegStatus` bzw. Tokens.
3. `NewDisc.svelte`:
   - Texte auf „DVD- oder Blu-ray-Ordner“ erweitern; Dateifilter um `iso`
     (Blu-ray) herum neutral benennen.
   - Nach der Analyse Blu-ray-Kopfzeile: Disc-Art, MKB-Version, BD+-Zustand,
     Fähigkeitsstufe, Disc-ID.
   - Warnungsliste aus `analysis.warnings` prominent; unlesbare Titel wie bisher.
   - `canExport` zusätzlich `false`, wenn Blu-ray-Analyse und Stufe `None` oder
     alle Titel `needsKey`; daneben Button „KEYDB aktualisieren“ und
     „Einstellungen“.
   - Ist gar kein Titel lesbar, liefert die Analyse seit Task_23 einen
     `BlurayProtected`-Fehlertext (Disc-ID und Handlungsweg, kein Titelobjekt).
     Diesen prominent mit denselben Buttons anzeigen; Einzelheiten über
     `blurayStatus().lastDisc` (Disc-ID, Grund).
4. `TitleTable.svelte`:
   - Blu-ray-Zeilen zeigen Playlistnummer, Segmentanzahl und
     Verschleierungs-Verdikt („bestätigt“, „verdächtig“, „Alternative“).
   - Aktion „Als richtige Playlist merken“ je Zeile → `bluraySetPlaylist`
     (Disc-ID + Nummer), danach Analyse neu laden (das Override wirkt in der
     nächsten Analyse; es gibt keine Live-Umschaltung im Core).
   - Beim Report mit Quelle `heuristic` Warnung „bitte prüfen“ sichtbar; die
     Alternativen der Gruppe sind vorhanden, aber abgewählt.
   - Bei `bdplusRisk` Warnsymbol mit Tooltip.
5. Einstellungen: Schalter „BD+ ohne VM/Tabellen zulassen“, KEYDB-URL/Pfad,
   Auto-Update; `BlurayStatus` unter `FfmpegStatus`.
6. Barrierefreiheit: `role="alert"` für Warnungen, `aria-label` für Chips,
   Tastaturbedienung der Playlist-Aktionen; Farben nur über Tokens.
7. `docs/design.md` um die neuen Zustände ergänzen.

## Tests

- `tests/ui/BlurayStatus.test.ts`: alle Stufen, KEYDB fehlt/leer/vorhanden,
  BD+-Warnungen, Update-Knopf ruft API, Fehleranzeige, Ladezustand.
- `tests/ui/NewDiscBluray.test.ts`: Blu-ray-Kopf, Warnungen, Export-Sperre bei
  Stufe `None`/`needsKey`, Freigabe bei `Aacs`, KEYDB-Knopf.
- `tests/ui/TitleTableBluray.test.ts`: Playlistnummer/Verdikt sichtbar,
  Override-Aufruf, `bdplusRisk`-Hinweis, Alternativen abgewählt.
- `tests/ui/SettingsBluray.test.ts`: Schalter und Felder werden gespeichert.
- Bestehende `NewDisc`/`TitleTable`-Tests bleiben gültig (nur neue optionale
  Felder).

## Manuelles Prüfprotokoll

1. Einstellungen ohne DLLs/KEYDB → Stufe „nur Metadaten“, jeder fehlende
   Bestandteil mit Beschaffungshinweis.
2. KEYDB aktualisieren → Fortschritt, danach Einträge und Alter sichtbar.
3. Blu-ray-Analyse ohne Schlüssel → Titelliste sichtbar, Export gesperrt,
   Meldung mit Disc-ID.
4. Mit Schlüssel → Export frei; Warnungen (BD+, Verschleierung) sichtbar.
5. Verschleierte Disc: falsche Playlist manuell wählen, merken, App neu starten
   → Auswahl bleibt.
6. Tastaturbedienung und Screenreader-Beschriftungen prüfen; Light/Dark.

## Risiken und Alternativen

- Zu viele Warnungen ermüden. Deshalb drei Ebenen: Info, Warnung, Blockade;
  BD+-Risiko nur bei tatsächlichem `BDSVM`.
- Statusabfragen können teuer sein (KEYDB). Zusammenfassung ist gecacht; die
  Karte lädt nur beim Öffnen der Einstellungen.
- Alternative: alles in die Einstellungen verbannen. Verworfen, weil die
  Disc-Entscheidung im Analysefluss fällt.

## Erkenntnisse für Folge-Agenten

- `KeydbSummary.ageDays` und `ObfuscationReport` waren bereits vorhanden; nur
  `SourceAnalysis.mkbVersion` fehlte und wurde in `inspect`/Analyse ergänzt.
- `$state` in Vitest-Props: `render(Komponente, $state({...}))` funktioniert,
  `$state` in einer Helferfunktion (ohne `.svelte`) wirft `rune_outside_svelte`.
  Bindbare Einstellungen deshalb als `$state`-Objekt im Test erzeugen und die
  Felder danach prüfen.
- Svelte 5 + `svelte-check`: `let x: Typ | null = $state(null)` wird als `never`
  inferiert, wenn der Typ nur optional genutzt wird. `let x = $state<Typ | null>(null)`
  behebt das.
- Export-Sperre: `bluray === null` (Status lädt noch) darf **nicht** sperren,
  sonst ist der Export bei jedem Start kurz tot; `(bluray?.level ?? "none")`
  als maßgebliche Stufe ist der stabile Ausdruck.
- Zahlen in der KEYDB-Karte mit `toLocaleString("de-DE")` formatieren, sonst
  passen die Punkt-Tausendertrenner der Tests nicht.
- BD+-Karte: zuerst VM, dann Tabellen prüfen – ein `ready`-VM mit fehlenden
  Tabellen ist kein Fehlerzustand, sondern der Normalfall mit Bildfehlerrisiko.
- Der Fehlerfall `BlurayProtected` kommt als String aus `analyzeSource`; die
  `catch`-Stelle zeigt ihn unverändert plus KEYDB-/Einstellungs-Knöpfe. Kein
  Umbau zu einem Fehlerobjekt nötig.
- Override wirkt erst in der nächsten Analyse; die Tabelle darf deshalb nicht
  versuchen, die Auswahl live umzuschalten (`remembered` ist nur UI-Feedback).
- `tests/ui/SettingsForm.svelte.test.ts` musste um die neuen Pflichtfelder in
  `Settings` ergänzt werden; das ist kein Abschwächen, sondern die
  Typvollständigkeit.
