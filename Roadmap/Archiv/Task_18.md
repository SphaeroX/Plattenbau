# Task_18 – Nicht lesbare Titel sichtbar machen, Folgen und Serien von Hand benennen

Nachtrag nach Roadmap-Ende (Nutzerwunsch vom 2026-12-01).

## Ziel

- Kann ein Titel bzw. eine Datei nicht gelesen werden, verschwindet er nicht mehr
  stillschweigend: Er bleibt an seiner Position sichtbar, ausgegraut, mit einer
  verständlichen Begründung.
- Die Episodenzählung verrutscht nicht mehr: Liest Folge 1, 2, 3, scheitert 4 und
  klappt 5, bleibt Folge 5 Episode 5.
- Episoden (Nummer und Titel), Extras und der Serien-/Filmtitel lassen sich von Hand
  eintippen, ohne einen Eintrag aus Dropdown oder Suchtreffern wählen zu müssen.

## Umsetzung (TDD)

1. Core `source`: `SourceAnalysis.unreadable: Vec<UnreadableTitle { number, name, reason }>`
   (serde-Default). DVD-Ordner: jeder fehlgeschlagene Titel; ISO: nur Kopierschutz-Fehler
   (andere Fehler markieren das Ende der Titelliste); Dateien: jede fehlgeschlagene Datei.
   `unreadable_reason()` übersetzt Fehler (Kopierschutz, beschädigt, Lesefehler, kein
   Zugriff, sonst ffprobe-Meldung). `titles` und `warnings` bleiben unverändert.
2. Core `matching`: neue Varianten `Assignment::NamedEpisodes { season, numbers, title }`
   und `Assignment::Unreadable { reason }`, Helfer `episodes()`/`is_exported()`.
   `propose_series_with_unreadable` / `propose_movie_with_unreadable` fügen nicht lesbare
   Titel in Titelreihenfolge ein; liegt ein solcher Titel zwischen zwei ausgewählten Titeln,
   hält er einen Episodenplatz frei. Ohne Episodenliste werden Titel ab der Startepisode
   fortlaufend nummeriert (Konfidenz 0,5). `estimate_start_episode` klemmt bei unbekannter
   Staffellänge (0) nicht mehr auf 1. `season_with_custom_titles` überträgt getippte Titel
   in die Staffel für die NFO-Dateien.
3. Core `naming`: getippter Titel ersetzt den Metadaten-Titel im Dateinamen; nicht lesbare
   Einträge bekommen keinen Pfad.
4. Tauri: `propose_plan` nimmt `unreadable` entgegen; Export/Warteschlange behandeln
   `NamedEpisodes` wie `Episodes` und schreiben getippte Titel in die NFO-Staffel.
5. UI: `TitleTable` zeigt nicht lesbare Titel ausgegraut mit Grund; `MatchTable` zeigt sie
   ohne Dropdown, bietet Episodennummer/-titel- und Extra-Namensfelder sowie
   „Episode (Nummer von Hand)“; neue Komponente `ManualMedia` („Nicht gefunden? Serie oder
   Film von Hand benennen“) auf der Zuordnungsseite (Auswahl mit `provider: "manual"`,
   ohne Metadaten/NFO; Staffeln 0–30 wählbar).

## Tests

- `tests/unreadable_titles.rs`: Analyse (Datei beschädigt, Kopierschutz, Lesefehler),
  Platzhalter in der Zuordnung, Film-Plan, Nummerierung ohne Episodenliste, Startepisode,
  Dateiname mit eigenem Titel, kein Export nicht lesbarer Titel, NFO-Titel, JSON-Form.
- `tests/ui/planManual.test.ts`, `tests/ui/MatchTableManual.svelte.test.ts`,
  `tests/ui/TitleTableUnreadable.svelte.test.ts`, `tests/ui/ManualMedia.test.ts`.
- Bestehende Tests unverändert.

## Manuelles Prüfprotokoll

1. Ordner mit `Folge 01.mkv` … `Folge 05.mkv` anlegen, `Folge 04.mkv` durch eine
   Textdatei ersetzen, einlesen: Zeile 04 ausgegraut, „Nicht lesbar“ + „Die Datei ist
   beschädigt …“, Checkbox gesperrt.
2. Zuordnung: Serie wählen → Titel 05 ist S01E05, Zeile 04 ausgegraut ohne Dropdown,
   Dateispalte „wird nicht exportiert“.
3. Episodentitel eintippen → Dateiname in der Vorschau ändert sich; nach dem Export steht
   der Titel auch in der `.nfo`.
4. „Nicht gefunden? … von Hand benennen“ → Serie „Meine Serie“, 1999 → Titel werden
   S01E01… nummeriert; Pfad `Serien/Meine Serie (1999)/Season 01/…`.

## Erkenntnisse für Folge-Agenten

- Neue Felder an `PlanItem`, `ArchiveItem` oder `ItemEpisode` würden die Struct-Literale in
  bestehenden Tests brechen; deshalb laufen eigener Titel und „nicht lesbar“ über neue
  `Assignment`-Varianten und der NFO-Titel über eine angepasste `Season`-Kopie.
- Überall, wo bisher `assignment != Ignore` geprüft wurde, gilt jetzt
  `assignment.is_exported()`; Episodeninhalt immer über `assignment.episodes()` lesen.
- Nicht lesbare Titel am Anfang oder Ende einer Disc belegen bewusst keinen Episodenplatz
  (könnten Menüs/Extras sein); der Nutzer korrigiert über „Erste Episode“ oder die
  Nummernfelder.
