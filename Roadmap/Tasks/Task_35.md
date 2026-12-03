# Task_35 – Serie oder Film erkennen (keine Filme im Serienordner)

## Ziel

Plattenbau erkennt selbst, ob eine Disc eine Serie oder einen Film enthält, und
verhindert, dass ein Film im Serienordner (`Serie (Jahr)/Season NN/…`) landet
oder umgekehrt. Die Erkennung ist ein Vorschlag; der Nutzer kann sie ändern,
bekommt aber einen deutlichen Hinweis, wenn Wahl und Disc nicht zusammenpassen.

## Hintergrund

- Nutzernotiz (2026-12-03): „Zwischen Serien und Filmen soll erkannt werden und
  dass nicht Filme in Serienordner landen.“
- Heute: `Match.svelte` startet mit `kind = "auto"`; nur wenn `guess_disc`
  (`core/src/disclabel.rs`) eine Staffel im Disc-Namen findet, wird „Serie“
  gesetzt. Die Suche (`MetadataService::search`) liefert Serien- und Film-Treffer
  gemischt; ein Klick auf einen Serien-Treffer macht aus jeder Disc eine Serie.
  Die Titelstruktur der Disc wird dafür nicht ausgewertet.
- Erster Schritt: den Fehlerweg nachstellen (welcher Klick/welche Zuordnung legt
  einen Film in einen Serienordner?) und als fehlschlagenden Test festhalten.

## Abhängigkeiten

- Task_08 (Episodenzuordnung), Task_09 (Benennung), Task_07 (Suchdialog).

## Umsetzung (TDD)

1. Core, reine Logik (z. B. `core/src/matching.rs` oder neues `media_kind.rs`):
   `guess_kind(titles, label_guess) -> KindGuess { kind, confidence, reason }`.
   Signale:
   - Ein dominanter Titel ≥ 70 min, der Rest kurz (Extras) → Film.
   - Mehrere ausgewählte Titel ähnlicher Länge (z. B. 18–65 min, Streuung klein)
     → Serie.
   - Staffel-/Disc-Angabe im Label (`guess_disc`) → Serie (stark).
   - „Play all“-Titel (≈ Summe anderer Titel) nicht als Film werten.
   - `reason` als kurzer deutscher Text für die Oberfläche
     („1 Titel mit 1:52 h – sieht nach einem Film aus“).
2. Tauri: `guess_disc` bzw. die Analyse liefert `KindGuess` mit; `Match.svelte`
   setzt `kind` daraus vor (statt „auto“) und sucht gezielt; „Typ“ bleibt
   umschaltbar.
3. Trefferliste: Treffer der erkannten Art zuerst; die andere Art bleibt
   sichtbar, aber nachrangig.
4. Plausibilitätsprüfung vor dem Weiter/Einreihen: Wahl „Serie“ bei
   Film-Erkennung mit hoher Sicherheit (oder umgekehrt) → Hinweis mit
   Begründung und Knopf „Trotzdem als Serie“ / „Als Film behandeln“. Kein
   stilles Überschreiben der Nutzerwahl.
5. Doku: `docs/architecture.md` (Erkennung), `docs/design.md` (Hinweis).

## Tests

- `tests/media_kind.rs`: Film mit Extras; Serien-Disc mit 4–6 Episoden;
  Serien-Disc mit Play-all-Titel; Doppelfolge (2 × Länge) bleibt Serie;
  Label mit Staffel schlägt Laufzeiten; kurzer Film (~75 min) mit Extras;
  leere/alles abgewählte Disc → unsicher.
- Vitest: `Match` übernimmt die erkannte Art; Hinweis bei Widerspruch;
  Trefferreihenfolge.

## Manuelles Prüfprotokoll

- Two and a Half Men S1 D1 → Serie; ein echter Film (DVD) → Film, landet als
  `Film (Jahr)/Film (Jahr).mkv`.

## Risiken

- Miniserien mit spielfilmlangen Folgen (z. B. Doctor Who Specials) und
  Filmsammlungen auf einer Disc: Erkennung bleibt Vorschlag, Nutzer entscheidet.

## Erkenntnisse für Folge-Agenten

(wird beim Abschluss ergänzt)
