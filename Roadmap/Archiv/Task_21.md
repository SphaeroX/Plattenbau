# Task_21 – Blu-ray-Playlists lesen und als Titel abbilden

## Ziel

Blu-ray-Titel (Playlists) werden ohne Entschlüsselung aufgelistet: Nummer,
Laufzeit, Kapitel, Clip-/Segmentkarte und vorhandene Spuren. Damit ist die
Quellenanalyse auch dann möglich, wenn noch kein Schlüssel vorliegt, und der
Nutzer sieht vor dem Entschlüsseln, was auf der Disc ist.

## Hintergrund

- FFprobe allein ist ungeeignet: Es verbirgt Playlists unter 3 Minuten und
  braucht für Streams bereits entschlüsselbare Daten.
- `BDMV/PLAYLIST/*.mpls` ist ein dokumentiertes, öffentliches Containerformat.
  libbluray (`src/libbluray/bdnav/mpls_parse.c`, LGPL) zeigt das Layout; eine
  reine Leseteilmenge ist klein und gut testbar.
- Der Blu-ray-Titelbegriff ist eine Playlist, nicht eine DVD-Titelnummer.
  `TitleInput` muss das abbilden, damit Export/Queue unverändert funktionieren.
- Ein MPLS enthält `IN`/`OUT`-Zeiten in 45.000 Ticks/Sekunde, PlayItems mit
  5-stelliger Clip-ID und optional Angstwinkel sowie eine STN-Tabelle mit
  Stream-Einträgen (PID, Typ, Sprachcode).
- Blu-rays enthalten oft hunderte Playlists (Extras, Trailer, verschleierte
  Fassungen). Ohne Laufzeit-/Kapitel-/Spurangaben ist keine sinnvolle Auswahl
  möglich.

## Abhängigkeiten

- Task_20 (`BlurayFolder`/`BlurayIso`, `TitleInput`-Umfeld, Capability).

## Umsetzung (TDD)

1. Neues Modul `bluray::mpls` mit reinem Parser:
   - Signatur `MPLS`, Version `0200`, `PlayListStart`, `PlayListMarkStart`,
     `ExtensionDataStart` (Big-Endian, 20-Byte-Kopf).
   - PlayList: Länge, PlayItem-Anzahl, SubPath-Anzahl; jedes PlayItem:
     Clip-ID (5 ASCII-Ziffern), Codec-ID (`M2TS`), `connection_condition`,
     Multi-Angle-Flag, `IN`- und `OUT`-Zeit, UO-Maske, Random-Access-Flag,
     Still-Modus; danach STN-Tabelle mit Stream-Einträgen (Typ, PID,
     Sprachcode, soweit im jeweiligen Coding-Info vorhanden).
   - Marken: Typ 1 = Kapitel, Zeit → Sekunden.
   - Alle Längenfelder mit Grenzen prüfen; fehlerhafte Playlists liefern
     `MplsError` und werden übersprungen, nicht die ganze Analyse abgebrochen.
   - Harte Obergrenzen (z. B. 1.000 PlayItems, 100 Streams je PlayItem) gegen
     Speicher-Ausreißer.
2. `BlurayInfo` in `source` (Disc-ID, MKB-Version, `aacs`, `bdplus`,
   Fähigkeitsstufe) und `TitleInput::BlurayTitle { path: PathBuf, playlist: u32 }`.
   `input_args`: `-playlist <N>` vor `-i` bzw. vor der Eingabe, danach
   `bluray:<pfad>`; bei `with_i` zusätzlich `-i`. DVDs bleiben unverändert.
   Die Rohdaten liefert bereits `bluray::inspect(root)` aus Task_20 – nicht neu
   parsen, nur in die Anzeigeform überführen (`BlurayIso` hat keine Dateien im
   Image; dort bleiben die Angaben leer).
3. Analysezweig für `BlurayFolder`/`BlurayIso`: der Platzhalterzweig aus Task_20
   (leere Titel + Warnungen) wird ersetzt. `PLAYLIST`-Ordner lesen, je
   Datei `NNNNN.mpls` parsen, Titel anlegen, `number` = Playlistnummer,
   `duration_secs` = Summe der PlayItem-Längen, Kapitel aus Marken, Spuren aus
   STN (Sprachcodes normalisieren, unbekannt = `und`). Die STN-Spuren sind
   vorläufig; sobald Task_23 entschlüsseln kann, gewinnt der ffprobe-Befund.
4. Bestehende Heuristik `flag_titles` weiterverwenden, zusätzlich Playlists
   unter 3 Minuten als `Short` markieren. Playlists ohne PlayItems sind
   unlesbar mit Begründung.
5. `Title` bekommt `bluray: Option<BlurayTitleInfo>` mit Playlistnummer,
   Angle (1), Segmentkarte, PlayItem-Anzahl und späterem
   Verschleierungs-Verdikt. Serialisierung camelCase.
6. `BlurayFolder`/`BlurayIso` in Fortschritt, Anzeigename und Basisordner
   einhängen; `.iso`-Blu-ray-Basis ist die Datei selbst.
7. Tests-Fixtures als kleine Byte-Arrays im Test (kein echtes MPLS nötig).

## Tests

- `tests/bluray_mpls.rs`: gültige Datei mit zwei PlayItems und Marken; Länge
  und Kapitel korrekt; Multi-Angle; unbekannter Codec; abgeschnittene Längen;
  falsche Signatur; Obergrenzen; 0 PlayItems.
- `tests/bluray_source.rs` (erweitern): Playlist-Ordner wird gelesen, `.mpls`
  sortiert, fehlerhafte Datei erzeugt Warnung + unlesbaren Eintrag, leere Disc
  → `Unsupported`; Fortschritt zählt Dateien.
- `tests/bluray_input.rs`: `input_args` für ffprobe und ffmpeg, Reihenfolge von
  `-playlist`, `-i` und URL, Sonderzeichen im Pfad, ISO-Pfad.
- `tests/bluray_capability.rs`: Blu-ray-Titel ohne Schlüssel bleiben lesbar
  (Metadaten), `selected` folgt der Heuristik.
- Bestehende DVD-/Datei-Tests bleiben unverändert grün.

## Manuelles Prüfprotokoll

1. Blu-ray mit vielen Extras einlesen → Titel mit Laufzeit, Kapiteln und
   Sprachen; Extras als `Short` vorab abgewählt.
2. Serie mit einer Playlist pro Episode → jede Episode erscheint als Titel.
3. Datei mit falscher Endung im `PLAYLIST`-Ordner → Warnung, Rest wird gelistet.
4. `BDMV/index.bdmv` direkt wählen → gleiche Liste wie über den Wurzelordner.
5. Blu-ray-ISO → gleiche Liste, Basis ist die ISO.

## Risiken und Alternativen

- MPLS-Varianten (3D, Angle-Blöcke, SubPaths) können den Parser überfordern.
  Erst nur Hauptpfad ohne SubPaths parsen; Unbekanntes überspringen.
- Wenn der Parser zu brüchig wird: libbluray per `libloading` anbinden und
  `bd_get_titles` nutzen. Verworfen als Start, weil FFI-Layout und
  Fehlerbehandlung mehr Risiko bergen als ein reiner Parser.
- Streamangaben aus STN sind unvollständig. Sie dienen nur der Vorauswahl; die
  verbindlichen Spuren liefert später ffprobe.

## Erkenntnisse für Folge-Agenten

- MPLS-Layout wie implementiert: 20-Byte-Kopf (`MPLS`, `0200`, PlayList-,
  Mark-, Extension-Offset), Playlist ab `PlayListStart` mit `len`(u32),
  reserviert(2), PlayItem-Zahl(2), SubPath-Zahl(2); je PlayItem `len`(u16),
  Clip-ID(5), Codec(4), Flags(2), STC(1), IN(4), OUT(4), UO(8), Random(1),
  Still(2), [Angles], STN. Marken: `len`(u16), Anzahl(2), je Marke
  reserviert(1), Typ(1), PlayItem-Ref(2), Zeit(4), PID(2), Dauer(4).
  Achtung: Der STN-Eintrag hat ein eigenes Coding-Längenbyte an Position 3;
  Sprachbytes folgen ab Position 4 (nicht 3).
- Der Analysezweig ruft **kein** ffprobe: `probe_title` bleibt Blu-rays bis
  Task_23 unberührt. Task_23 ersetzt die STN-Spuren durch den echten Befund.
- `TitleInput::BlurayTitle` erzeugt `-playlist N` gefolgt von `bluray:<pfad>`,
  bei ffmpeg mit `-i` davor. ISO-Pfade funktionieren unverändert.
- Ordner ohne `BDMV/PLAYLIST` → Analyse bleibt erfolgreich, aber leer
  (Hinweis). Vorhandener, aber leerer `PLAYLIST`-Ordner → `Unsupported`.
  Nicht-numerische Dateien werden ignoriert, kaputte `.mpls` werden zu
  `unreadable` plus Warnung.
- `Title.bluray` (`BlurayTitleInfo`) trägt Playlist, Angle-Zahl, PlayItem-Zahl,
  Clip-Karte und `obfuscated` (Task_25). Serde camelCase, `#[serde(default)]`
  für alte Warteschlangen-Dateien.
- Testhelfer: `common::mpls_blob(len_secs, chapters)` und
  `common::fake_bluray_with_playlists(name, &[(name, bytes)])`.
- Grenzen des Parsers: SubPaths und Extension-Daten werden übersprungen,
  Coding-Infos nur grob (Sprache); echte Discs können von der Annahme
  abweichen. Deshalb bleibt ffprobe maßgeblich.
