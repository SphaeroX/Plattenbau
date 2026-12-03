# Task_38 – Titelauswahl: Alle/Keine und Filter

## Ziel

In der Liste „Gefundene Titel“ (Seite „Neue Disc“) lassen sich Titel schnell
auswählen: alle markieren, alle abwählen und über Filter (Laufzeit min/max,
doppelte Längen ausblenden u. a.) gezielt eingrenzen.

## Hintergrund

- Nutzernotiz (2026-12-03): „alle markieren auf einen Klick oder alle
  deselektieren … Filter, z. B. Laufzeit min max, keine doppelten Längen.“
- Heute: `src/lib/components/TitleTable.svelte`, je Titel eine Checkbox
  (`titles[i].selected`), Kopfzeile „n Titel · m ausgewählt“. Unlesbare Titel
  stehen ausgegraut dabei. Die Echt-Disc-Prüfung (README, 0.4.1) hatte 17 Titel.

## Abhängigkeiten

- Task_18 (unlesbare Titel), Task_26 (Blu-ray-Flags in der Tabelle).

## Umsetzung (TDD)

1. Reine Logik in `src/lib/` (z. B. `titleFilter.ts`), zuerst Vitest:
   - `applyFilter(titles, filter) -> Set<number>` sichtbarer Titel;
   - Filter: Laufzeit min/max (Minuten), „doppelte Längen ausblenden“
     (gleiche Dauer ± 2 s und gleiche Spuren → nur den ersten zeigen; typisch
     für Winkel-/Duplikat-Titel), „kurze Titel ausblenden“ (< 2 min,
     Menüschleifen), optional „Play-all ausblenden“ (Logik aus Task_35/36
     wiederverwenden, falls vorhanden).
2. Knöpfe „Alle“ / „Keine“ wirken auf die *sichtbaren* Titel; unlesbare und
   gesperrte Titel bleiben unberührt.
3. Filterleiste kompakt über der Tabelle; Zustand im `session`, damit er beim
   Seitenwechsel erhalten bleibt; „Filter zurücksetzen“.
4. Ausgeblendete, aber ausgewählte Titel: Zähler zeigt es an („2 ausgewählte
   Titel ausgeblendet“), damit nichts unbemerkt exportiert wird.
5. Doku: `docs/design.md` (Filterleiste).

## Tests

- `tests/ui/titleFilter.test.ts`: min/max, Grenzen inklusive, Duplikate,
  Kombination mehrerer Filter, leere Liste.
- `tests/ui/TitleTable*.test.ts`: Alle/Keine wirkt nur auf Sichtbare,
  unlesbare Titel bleiben abgewählt, Zähler-Hinweis.

## Manuelles Prüfprotokoll

- Disc mit vielen Titeln: Filter 20–60 min + Duplikate aus → nur Episoden
  bleiben übrig.

## Erkenntnisse für Folge-Agenten

- „Doppelte Längen“: gleiche Dauer ± 2 s **und** gleiche Ton-/Untertitelsprachen wie ein früherer sichtbarer Titel, oder Flag `duplicate`. Es bleibt immer der erste stehen.
- „Play-All“: Flag oder Summe von ≥ 3 anderen (unmarkierten, nicht kurzen) Titeln, ± max(3 %, 60 s) – dieselbe Regel wie `is_sum_of_parts` in `core/src/matching.rs`; bei Änderung beide anpassen.
- Unlesbare Titel werden nie ausgeblendet und von Alle/Keine nicht berührt.
- Ausgeblendete Titel behalten ihre Auswahl (werden exportiert); der Hinweis „… ausgeblendet – wird trotzdem exportiert“ macht das sichtbar. Wer das anders will, müsste beim Ausblenden abwählen – bewusst nicht gemacht, damit Filtern nichts verändert.
- Manuelles Prüfprotokoll (echte Disc, Filter 20–60 min + Doppelte aus) steht aus.
