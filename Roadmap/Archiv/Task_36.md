# Task_36 – Bessere automatische Episodenzuordnung

## Ziel

Die automatische Zuordnung Titel → Episode wird robuster: Abweichungen bleiben
klein, ein einzelner Ausreißer verschiebt nicht alle folgenden Episoden, und
unsichere Zuordnungen sind klar markiert statt still falsch.

## Hintergrund

- Nutzernotiz (2026-12-03): „die automatische Zuordnung … da kannst du mal
  drüberschauen, dass die Abweichung nicht zu groß wird.“
- Heute (`core/src/matching.rs`, `propose_series_with_unreadable`): rein
  gierig, Titel in Disc-Reihenfolge gegen die nächste Episode. Toleranz
  `max(10 %, 180 s)`; liegt ein Titel außerhalb, bekommt er trotzdem die
  nächste Episode (nur niedrigere `confidence`), der Cursor läuft weiter.
  Mehrfachfolgen nur, wenn der Titel *länger* ist; ein zu kurzer Titel, der
  kein Extra ist (< `extra_ratio`), wird trotzdem Episode.
- Folgen: Ein Bonus-Titel in Episodenlänge, ein Play-all-Titel oder eine
  fehlende Episode verschiebt die gesamte restliche Disc.

## Abhängigkeiten

- Task_08, Task_18 (unlesbare Titel halten Episodenplätze frei), Task_35
  (Play-all-Erkennung kann geteilt werden).

## Umsetzung (TDD)

1. Zuerst Tests mit echten Fällen schreiben (rot): Play-all-Titel zwischen
   Episoden, Bonus in Episodenlänge, Disc beginnt mit fehlender Episode,
   Doppelfolge, Episoden mit stark unterschiedlicher Laufzeit (TMDB-Laufzeiten
   je Episode statt Median).
2. Zuordnung als Alignment statt gierig: dynamische Programmierung über
   (Titel i, Episode j) mit Kosten = relative Abweichung; Schritte
   „1 Titel → 1 Episode“, „1 Titel → k Episoden (2–4)“, „Titel überspringen
   (Extra)“, „Episode überspringen“ (mit Strafkosten). Reihenfolge bleibt
   monoton. Startepisode aus `estimate_start_episode` als weiche Vorgabe.
3. Play-all-Titel (Länge ≈ Summe anderer ausgewählter Titel, Kapitelgrenzen
   passen) → als Extra/abgewählt vorschlagen, nicht als Mehrfachfolge.
4. Abweichung begrenzen: Zuordnungen außerhalb der Toleranz werden in der
   Oberfläche als „unsicher – bitte prüfen“ markiert (vorhandene
   `confidence` < `CONFIDENT`), nie stillschweigend als sicher.
5. `MatchRules`-Werte prüfen und begründen (Toleranz, `extra_ratio`,
   Strafkosten); Konstanten dokumentieren.
6. Doku: `docs/architecture.md` (Zuordnungsverfahren).

## Tests

- `tests/matching.rs` erweitern (bestehende Tests bleiben unverändert grün):
  die Fälle aus Schritt 1, außerdem „alles passt“ (keine Verschlechterung),
  Mehrteiler an Kapitelgrenzen, unlesbarer Titel in der Mitte.
- `tests/matching_export.rs` weiter grün.

## Manuelles Prüfprotokoll

- Two and a Half Men S1 D1 (17 Titel) analysieren, Vorschlag mit der
  tatsächlichen Episodenfolge vergleichen; Ergebnis hier notieren.

## Risiken

- DVD-Reihenfolge ≠ Ausstrahlungsreihenfolge (siehe README): Alignment bleibt
  monoton; Umsortierungen korrigiert weiter der Nutzer.

## Erkenntnisse für Folge-Agenten

- Der gierige Algorithmus ist ersetzt; Kettenregeln: `align` (Laufzeiten bekannt) bzw. `sequential` (keine Liste/keine Laufzeiten). Chapter-Split bei Mehrfachfolgen unverändert in `push_multi`.
- Kosten in relativer Abweichung: Ein Ausreißer bis ~45 % bleibt Episode (Extra kostet 0,5); eine fehlende Episode wird nur übersprungen, wenn der Titel dadurch klar besser passt (> 0,4 Abweichung). Bei gleich langen Episoden kann ein Bonus in Episodenlänge grundsätzlich nicht erkannt werden – dann entscheidet der Nutzer.
- Die Startepisode aus `estimate_start_episode` ist nur nach vorn weich (Episoden überspringen); früher beginnen geht nicht.
- „Kapitelgrenzen passen“ beim Play-all wurde nicht umgesetzt: Summe von ≥ 3 Titeln reicht in den Testfällen; bei Fehlerkennung zuerst hier nachschärfen.
- Manuelles Prüfprotokoll steht aus (kein Laufwerk am Entwicklungsrechner), in README unter Auffälligkeiten vermerkt.
