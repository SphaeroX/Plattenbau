# Task_25 – Playlist-Verschleierung (Screen Pass) erkennen und auflösen

## Ziel

Discs mit hunderten falschen Playlists sollen nicht die falsche Filmfassung
archivieren. Plattenbau erkennt Verschleierung, wertet vorhandene Signale aus
(`disc.inf`, BD-J-Einstieg), schlägt die plausibelste Playlist vor, warnt bei
Unsicherheit und merkt sich eine manuelle Wahl dauerhaft pro Disc.

## Hintergrund

- Screen Pass legt viele gleich lange `.mpls` an, die dieselben Segmente in
  anderer Reihenfolge mischen. Nur die BD-J-Menülogik kennt die richtige.
- libbluray ohne Java führt kein BD-J aus. Ein vollständiger BD-J-Nachbau ist zu
  schwer; es bleiben Signale und Heuristik.
- AnyDVD/Xreveal schreiben bei erkannter Verschleierung eine `disc.inf` in die
  Disc-Wurzel: `[disc] … playlists=977, 637` (erste = Standard). Liegt sie vor,
  ist sie die beste Quelle.
- `BDMV/index.bdmv` (FirstPlayback/MovieObject) und `BDMV/MovieObject.bdmv`
  enthalten Sprungbefehle auf eine Playlist (`PlayPL`). Das ist ein starkes
  Signal, wenn die Disc es unverschleiert hinterlegt.
- Heuristik kann irren. Deshalb: immer Handauswahl, Alternativen sichtbar
  lassen, nie stillschweigend „bestätigt“ behaupten.

## Abhängigkeiten

- Task_21 (Playlists, Segmentkarten, Titelmodell).

## Umsetzung (TDD)

1. `bluray::obfuscation`:
   - `parse_disc_inf(text) -> DiscInf { playlists: Vec<u32>, speedmenu: Option<bool> }`
     tolerant: Groß-/Kleinschreibung, Leerzeichen, Komma/Semikolon/Whitespace,
     nur 5-stellige Nummern; unbekannte Schlüssel ignorieren.
   - `bdj_hints(root) -> Vec<u32>`: `index.bdmv` Header prüfen, FirstPlayback-
     Mobjekt lesen, in `MovieObject.bdmv` dessen Befehle lesen und `PlayPL`
     (0x51) extrahieren; jeder Fehler → leere Liste, nie Abbruch.
   - `group_playlists(titles) -> Vec<PlaylistGroup>`: Gruppen mit Laufzeit
     ±1,0 s **und** Segmentüberlappung ≥ 50 %; nur Gruppen ab 5 Playlists gelten
     als verdächtig.
   - `score(group) -> i32`: monoton steigende Clip-IDs, wenige Wiederholungen,
     viele unterschiedliche Clips, mehr Audiospuren, alle Clips vorhanden;
     Abzüge für Sprünge/fehlende Clips.
   - `resolve(titles, signals, override) -> Option<Verdict>`; `Verdict`:
     `Override(u32)`, `DiscInf(u32)`, `BdjHint(u32)`, `Heuristic(u32, score)`.
     Nur `Heuristic` löst eine Warnung aus.
2. `Title.obfuscation: Option<ObfuscationVerdict>` (`confirmed`, `suspected`,
   `alternative`); `SourceAnalysis.obfuscation: Option<ObfuscationReport>`
   (Gruppengröße, Quelle, gewählte Playlist, Warnung). `Title.bluray.obfuscated`
   gibt es bereits aus Task_21 (Standard `false`) und wird hier gesetzt.
3. Auto-Auswahl: `Override`/`DiscInf`/`BdjHint` → gewählter Titel selektiert,
   gleich lange Alternativen abgewählt aber sichtbar; `Heuristic` → bester
   Kandidat selektiert, Warnung „Playlist-Verschleierung erkannt, bitte
   prüfen“, alle anderen Kandidaten abgewählt.
4. Overrides: `%APPDATA%\bluray\playlists.json` als `{ "<disc_id>": <playlist> }`,
   atomar, tolerantes Lesen, kaputte Datei → leer + Warnung. Funktionen
   `load_overrides`, `set_override(disc_id, playlist, path)`; Command
   `bluray_set_playlist` (Task_26 verdrahtet).
5. Export/Queue: gewählte Playlist ist die des selektierten Titels; keine
   Sonderlogik nötig. Alternatives Exportieren bleibt möglich.
6. Warnungen klar formulieren; ohne Signale und ohne verdächtige Gruppe keine
   Änderung an der bisherigen Auswahl.

## Tests

- `tests/playlist_obfuscation.rs`:
  - `disc.inf` mit `playlists=977, 637`, Leerzeichen, Großschreibung, Müll,
    fehlendem `[disc]`, ungültigen Nummern.
  - `index.bdmv`/`MovieObject.bdmv` mit `PlayPL`; abgeschnittene Dateien,
    fremde Befehle, kein FirstPlayback.
  - Gruppierung: 20 gleich lange Playlists mit gemischten Clips → verdächtig;
    zwei Fassungen mit 3 Minuten Unterschied → nicht verdächtig.
  - Scoring wählt die monotone, vollständige, spurreiche Variante.
  - Vorrang Override > `disc.inf` > BD-J > Heuristik.
  - Overrides: Lesen/Schreiben, ungültiges JSON, fehlende Disc-ID, Atomarität.
  - Keine Signale → Auswahl unverändert.
- `tests/bluray_source.rs`: Warnung und `obfuscation`-Report landen in der
  Analyse; Alternativen sind abgewählt, aber vorhanden.
- `tests/ui/MatchTable...` (Task_26): Auswahl umschalten setzt Override.

## Manuelles Prüfprotokoll

1. Screen-Pass-Disc mit `disc.inf` → richtige Playlist vorausgewählt und
   bestätigt markiert; Warnung nennt die Quelle.
2. Dieselbe Disc ohne `disc.inf` → Warnung „bitte prüfen“, Vorschlag sichtbar;
   nach Sichtprüfung falsche Playlist wählen → Auswahl bleibt nach Neustart
   erhalten (Override).
3. Normale Disc mit zwei Schnittfassungen (unterschiedliche Länge) → keine
   falsche Warnung.
4. `disc.inf` auf eine falsche Nummer ändern → Override gewinnt.
5. BD-J-Disc ohne Verschleierung → BD-J-Hinweis darf die normale Auswahl nicht
   kaputt machen.

## Risiken und Alternativen

- `disc.inf` stammt von Fremdsoftware und kann fehlen/veraltet sein; sie wird
  nur gelesen, nie erzeugt.
- BD-J-Parser ist best effort. Fehler dürfen nur den Hinweis kosten.
- Heuristik ist nie sicher. Deshalb Alternativen und Override.
- Alternative: Java/BD-J ausführen. Zurückgestellt (Laufzeit, libbluray-BDJ,
  Menüführung).

## Erkenntnisse für Folge-Agenten

- `disc.inf` wird nur gelesen, nie geschrieben. Ziffern: 1–5 Stellen, `0` und
  Duplikate fallen weg; Schlüssel case-insensitiv. `read_disc_inf` nimmt nur die
  Disc-Wurzel, nicht Unterordner.
- `bdj_hints` liest ausschließlich `BDMV/MovieObject.bdmv`, verlangt `MOBJ0200`
  und sucht `0x51`-Befehle; drei Folgebytes ergeben die Playlist (führende Null
  wird toleriert). Jeder Fehler → leere Liste.
- `group_playlists`: Laufzeit ±1 s **und** gegenseitige Überlappung ≥ 50 %
  (Clip gleich, Zeitfenster überlappt). Ab fünf Titeln gilt eine Gruppe; bei
  genau zwei Titeln wird das Paar trotzdem geliefert, damit `score` auch
  Schnittfassungs-Paare vergleichen kann. Titel ohne `bluray.segments` zählen nie.
- Vorrang in `resolve`: Override (nur wenn die Playlist existiert) > erster
  bekannter `disc.inf`-Eintrag (sonst erster überhaupt) > erster BD-J-Hinweis >
  bester Heuristik-Score. Unbekannte Signalnummern liefern trotzdem ein
  `Verdict`; `apply_verdict` gibt dann `None` zurück und ändert nichts.
- `apply_verdict` setzt beim Treffer `confirmed` (Override/`disc.inf`/BD-J) bzw.
  `suspected` (Heuristik, immer mit Warnung „bitte prüfen“), alle anderen
  Gruppenmitglieder `alternative` und `bluray.obfuscated = true`. Nur der
  Treffer bleibt `selected`; Titel außerhalb der Gruppe behalten ihre Auswahl.
- Der Analysezweig wendet das **nach** `flag_titles` an, damit die
  Verschleierungsentscheidung die Duplikat-Abwahl überstimmt. Fehlt `APPDATA`,
  wird ohne Overrides gearbeitet. `AnalyzeOptions.overrides_path` existiert für
  Tests.
- Overrides: `%APPDATA%\bluray\playlists.json`, `{disc_id: playlist}`, Schreiben
  über `.json.tmp` + Rename mit Fallback. Kaputtes JSON → leer + Warnung; die
  Datei wird nicht gelöscht.
- MPLS liefert jetzt `in_ticks`/`out_ticks`; `BlurayTitleInfo.segments` trägt sie
  ins Titelmodell. `SourceAnalysis.obfuscation` ist der Report, `Title.obfuscation`
  das Rollenmerkmal.
- **Wichtig für Task_26:** `bluray_set_playlist(discId, playlist)` existiert; das
  Override wirkt erst bei der nächsten Analyse. `heuristic` ist nie „bestätigt“.
- Tests: `tests/playlist_obfuscation.rs` (14), `tests/bluray_source.rs`
  (Report/Warnung/`disc.inf`). Manuell offen: echte Screen-Pass-Disc mit/ohne
  `disc.inf`, Sichtprüfung, falsche `disc.inf` gegen Override, BD-J ohne
  Verschleierung. Kein Laufwerk im Entwicklungsrechner.
