# Task_39 – Warteschlange: Neueste oben, Fertige einklappen, Aufräumen

## Ziel

Die Warteschlange bleibt übersichtlich: neue Aufträge stehen oben, fertige
Aufträge klappen zu einer Zeile zusammen (Akkordeon) und lassen sich mit einem
Klick („Aufräumen“) aus der Liste entfernen.

## Hintergrund

- Nutzernotiz (2026-12-03): Fertige wie ein Akkordeon zusammenklappen, Fertige
  per Knopf entfernen, Neueste immer oben.
- Heute: `src/lib/components/QueueView.svelte` zeigt `queue.jobs` in
  Speicherreihenfolge (`add_job` in `src-tauri/src/queue_cmds.rs` hängt hinten
  an); Einzelentfernen über `Queue::remove` (`core/src/queue.rs`).
- Wichtig: Die **Abarbeitungsreihenfolge** (`schedule`, `move_job`) bleibt
  unverändert FIFO. Nur die Anzeige wird umgedreht; „nach oben/unten
  verschieben“ muss in der umgedrehten Anzeige richtig herum wirken.

## Abhängigkeiten

- Task_13 (Warteschlange), Task_14 (Archiv-Sicherheit).

## Umsetzung (TDD)

1. Core: `Queue::remove_finished() -> Vec<u64>` entfernt Aufträge mit Status
   `done` (optional auch `cancelled`; `failed` bleibt, damit „Wiederholen“
   möglich ist) samt Arbeitsresten (`remove_job_work`). Archivdateien werden
   **nie** angefasst – nur Listeneinträge.
2. Tauri-Befehl `queue_remove_finished`, speichert und sendet das Update.
3. UI-Logik in `src/lib/queue.ts`: `displayOrder(jobs)` (neueste zuerst),
   `isCollapsed(job, expanded)`; Vitest zuerst.
4. `QueueView`: fertige Aufträge standardmäßig eingeklappt (eine Zeile:
   Titel, „Fertig“, Dateianzahl, Zeitpunkt), aufklappbar; Knopf „Aufräumen
   (n fertig)“ nur sichtbar, wenn es Fertige gibt. Hoch/Runter-Knöpfe in der
   umgedrehten Ansicht korrekt.
5. Doku: `docs/design.md` (Warteschlange), `docs/architecture.md` (neuer Befehl).

## Tests

- `tests/queue_model.rs`: `remove_finished` entfernt nur `done`
  (bzw. `cancelled`), laufende/wartende/fehlerhafte bleiben, IDs stimmen;
  Archivdateien bleiben unangetastet.
- `tests/ui/QueueView.test.ts`: Reihenfolge neueste oben, Fertige eingeklappt
  und aufklappbar, Aufräumen-Knopf ruft den Befehl, Verschieben wirkt richtig
  herum.

## Manuelles Prüfprotokoll

- Drei Aufträge, einer fertig: eingeklappt, Aufräumen entfernt nur ihn;
  App-Neustart zeigt den gespeicherten Stand.

## Erkenntnisse für Folge-Agenten

- „Aufräumen“ entfernt nur `Done`. Abgebrochene haben in der Oberfläche „Erneut“ (`transition(Cancelled, Retry)` ist erlaubt) und bleiben deshalb wie Fehlerhafte stehen.
- `remove_finished` gibt die entfernten Jobs zurück (nicht nur IDs), damit der Command ihre Arbeitsreste löschen kann.
- Eingeklappt bleibt das „Protokoll“ als eigener Aufklapper sichtbar – ein älterer Test (`QueueView.test.ts`, „zeigt das Job-Protokoll“) rendert einen fertigen Auftrag und erwartet den Protokolltext.
- Kein Fertig-Zeitpunkt: `Job` hat kein solches Feld; bei Bedarf in einer Folge-Task ergänzen (`#[serde(default)]`).
- Manuelles Prüfprotokoll (drei Aufträge, Aufräumen, App-Neustart) steht aus.
