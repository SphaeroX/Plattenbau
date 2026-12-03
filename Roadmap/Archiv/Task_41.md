# Task_41 – Erkennung weiter härten

## Ziel

Die Titelerkennung (Duplikat, Play-All, Extras, Serie/Film, Episodenzuordnung)
arbeitet auf möglichst vielen echten DVDs und Blu-rays ohne Handkorrektur.
Jede falsch erkannte Disc wird zur Regressions-Fixture.

## Hintergrund

- Echte Disc „Two and a Half Men“ S1 D1 (2026-12-03): Duplikat nach Länge,
  Play-All verpasst, „YR1“ nicht als Staffel, TVmaze-Sendeplatz 30 min. Behoben
  im Nachtrag nach Task_40 (siehe README), Fixture
  `tests/fixtures/discs/two_and_a_half_men_s1d1.json`.
- Konzept eines Fable-5.2-Subagenten (Zusammenfassung unten); bereits umgesetzt:
  Struktur für DVD-Duplikate/Play-All (vereinfachte Form von P1.1), Startepisode
  ohne Extras (P1.3), Fixture-Replay ohne Export (P1.4), Laufzeitkalibrierung
  (einfache Form von P2.1).

## Stand

- Punkt 1 erledigt (Export-Knopf, `report::disc_fixture`, `expectChecked`).
- Punkt 5 teilweise: leere Fülltitel (echter Titel 9 der Sitcom-Disc, 58
  Sektoren, 0,48 s) erkennt die Analyse über ffprobe-Meldung und IFO-Spielzeit
  und führt sie in `SourceAnalysis.empty` (kein Slot, keine Warnung, ISO-Schleife
  läuft weiter). Offen: Kapitel aus der IFO.
- Punkt 9 erledigt (DVD und Blu-ray-Ordner, siehe docs/architecture.md);
  Blu-ray-Konzept eines dritten Fable-Subagenten: nur Lesefehler retten,
  Schlüsselfehler bleiben unlesbar, ISO und transparente Segmente nicht.
  Offen daraus: ISO-Schleife nur bei „Title N not found“ beenden; bei
  fehlgeschlagenem Neu-Auslesen einer BD-Kopie mit generischen Maps remuxen.
  Ursprüngliche Planung: **echt unlesbare Titel trotzdem sichern.** Heute erreicht die Sektorrettung nur Titel eines
  fehlgeschlagenen Auftrags; ein `UnreadableTitle` wird nie zum Auftrag. Plan:
  bei lesbarer IFO statt `UnreadableTitle` einen `Title` mit `rescue_pending`
  (Dauer aus der IFO, Spuren leer, ausgewählt) ausgeben; die Warteschlange
  nimmt für ihn immer `sector_copy`, prüft danach das VOB mit ffprobe
  (`VOB_INPUT_ARGS`), füllt Spuren/`stream_ids` und remuxt wie heute. UI-Chip
  „Wird gerettet“. Nur `BadStructure` (IFO und BUP kaputt) bleibt unlesbar.
  Außerdem: ISO-Schleife bricht heute bei jedem unklassifizierten Fehler ab,
  nur „Title N not found“ sollte sie beenden.

## Abhängigkeiten

- Task_35, Task_36, Task_38.

## Umsetzung (TDD, je Punkt zuerst eine rote Fixture oder ein roter Test)

1. **Fixture-Export in der App (P1.4):** Command `export_disc_fixture` + Knopf
   „Disc-Struktur für Fehlerbericht speichern“; reine Funktion
   `report::disc_fixture()` entfernt Pfade, Disc-ID, Schlüssel; `expect` wird von
   Hand ergänzt.
2. **Strukturmodell für Blu-ray (P1.1):** `Structure` auch aus MPLS-Clips
   (Clip + In/Out); identische Playlists = Duplikat, Verkettung = Play-All.
   Abstimmung mit der Verschleierungslogik aus Task_25.
3. **Flags `Variant`/`Part` (P1.2):** ≥ 80 % gemeinsame Sektoren bei anderer
   Dauer (Kinofassung/Extended, Seamless Branching) bzw. Titel liegt ganz in
   einem anderen (Kapitel-Titel eines Films).
4. **`guess_kind` mit Strukturbelegen (P1.5):** ≥ 3 gleichartige Titel in einer
   VTS auch über 70 min als Serie (z. B. 90-min-Folgen).
5. **Unlesbare Titel ohne Zellen (P2.2):** Dauer/Zellen aus der IFO in
   `UnreadableTitle`; leerer Platzhalter (0 Zellen) hält keinen Episodenplatz.
   Kapitel aus der IFO, wenn ffprobe keine meldet (DVD liefert oft 0).
6. **Play-All nur noch aus Flags im UI (P2.4):** `src/lib/titleFilter.ts`
   (heute eigene Summenregel) – ändert einen bestehenden Test aus Task_38, dafür
   Freigabe einholen.
7. **Label-Varianten (P2.3):** Zahlwörter (`SEASON_TWO`, `DISC_ONE`), `D1OF4`,
   `SEA1`/`SSN1`, `VOL` nur mit Staffel als Disc, generische Labels
   (`DVD_VIDEO`) → leere Suche, Blu-ray-Titel aus `BDMV/META/DL/bdmt_*.xml`.
8. **Später (P3):** ein langer Titel mit mehreren Episoden an IFO-Kapiteln
   teilen; Winkel sichtbar machen; Startepisode über Laufzeit-Signatur; BD-
   Episodenreihenfolge aus der Play-All-Playlist.

## Tests

- Je Punkt Unit-Tests wie im Konzept; jede neue echte Disc als Fixture in
  `tests/fixtures/discs/` (`tests/disc_fixtures.rs`).

## Manuelles Prüfprotokoll

- Weitere Discs der Sammlung (Serie mit 45-min-Folgen, Spielfilm mit
  Extended-Fassung, Blu-ray-Serie) per Lesetest prüfen und als Fixture ablegen.

## Erkenntnisse für Folge-Agenten

- Punkte 1–7 erledigt, aus P3 Winkel-Chip, Startepisode über Laufzeit
  (`matching::refine_start_by_runtime`) und Blu-ray-Reihenfolge aus der Play-All
  (`order_by_play_all`). **Offen:** einen langen Titel mit mehreren Episoden an
  IFO-Kapiteln teilen (Kapitel liefert `dvd::ifo::title_chapters`, Aufteilen im
  Export fehlt) und weitere echte Discs als Fixture.
- Echte Blu-ray „Marvel's The Avengers“ (2026-12-03, nur gelesen):
  `meta_title` liefert den Namen; Playlist 202 ist strukturell Play-All, 200/201
  sind eigens kodierte Extras-Rollen (nur über die Längensumme erkennbar, daher
  `flag_titles_with_segments`). Playlist 150 = Szenen 527 + 528, 528 ist kurz:
  kurze Teile einer strukturellen Play-All bleiben deshalb gewählt.
- Blu-ray-Segmente sind (Clip, In, Out); Schlüssel `(clip<<32)+ticks`.
  Verschleierte Discs liefern keine Struktur, dann gelten die Längenregeln.
- ffprobe-Dauer einer Playlist kann von der Segmentsumme abweichen (150: 124 s
  statt ~186 s); Struktur nie über Dauern prüfen.
- Kurze Titel dürfen Teile einer Play-All sein (Deleted Scenes), Duplikate nicht.
- Windows-Build: LNK1201 (PDB gesperrt) → `target/debug/deps/plattenbau_app_lib.pdb`
  und `plattenbau_app_lib.dll*` löschen.
