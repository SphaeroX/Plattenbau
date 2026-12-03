# Task_40 – Laufender Auftrag in der Seitenleiste

## Ziel

Egal auf welcher Seite der Nutzer ist: In der Seitenleiste unter
„Warteschlange“ sieht er, dass gerade gearbeitet wird – aktueller Auftrag,
Phase (Einlesen/Kodieren) und ein Fortschrittsbalken. Ein Klick führt zur
Warteschlange.

## Hintergrund

- Nutzernotiz (2026-12-03): „unter der Warteschlange … den aktuellen Status,
  … dass wir sehen, dass es gerade arbeitet. Diesen Balken mit reinnehmen.“
- Heute: `src/lib/components/Sidebar.svelte` hat nur den Navigationseintrag;
  Fortschrittslogik liegt in `src/lib/queue.ts` (`jobPercent`,
  `overallPercent`, `statusLabel`). Das Queue-Update-Ereignis kommt vom
  Backend; prüfen, ob es heute nur auf der Warteschlangen-Seite abonniert wird.

## Abhängigkeiten

- Task_13, Task_39 (Reihenfolge/Status-Darstellung der Warteschlange).

## Umsetzung (TDD)

1. Reine Logik in `src/lib/queue.ts`, Vitest zuerst:
   `activitySummary(queue) -> { label, percent, waiting } | null`
   (z. B. „Kodieren · Doctor Who S01E03 · 42 %“, „+2 wartend“); `null`, wenn
   nichts läuft.
2. Queue-Zustand app-weit halten (z. B. in `session.svelte.ts` bzw. einem
   eigenen Store), einmal beim Start laden und das Update-Ereignis global
   abonnieren, damit die Seitenleiste auch auf anderen Seiten aktuell ist.
3. `Sidebar`: kompakter Block unter „Warteschlange“ mit Text und schmalem
   Balken (`--ac`), barrierefrei (`role="progressbar"`, `aria-valuenow`);
   bei mehreren parallelen Kodierungen Gesamtfortschritt. Kein Block im
   Leerlauf.
4. Doku: `docs/design.md` (Seitenleiste), `docs/architecture.md`
   (app-weiter Queue-Store).

## Tests

- `tests/ui/queue*.test.ts`: `activitySummary` für Leerlauf, Einlesen,
  Kodieren, mehrere Aufträge, Fehler.
- Neuer `tests/ui/Sidebar.test.ts`: Block erscheint nur bei Aktivität,
  Prozentwert und Text, Klick wechselt zur Warteschlange.

## Manuelles Prüfprotokoll

- Auftrag starten, zu „Neue Disc“ und „Einstellungen“ wechseln: Balken läuft
  weiter; nach Abschluss verschwindet der Block.

## Erkenntnisse für Folge-Agenten

- Das Queue-Ereignis wurde vorher nur auf der Warteschlangen-Seite abonniert; jetzt hält die Seitenleiste `session.queue` app-weit aktuell. Wer die Seitenleiste in Tests rendert, muss `queueGet` und `onQueueChanged` aus `api` mocken.
- Der Fortschrittsbalken sitzt neben (nicht in) dem Knopf: Kinder eines Buttons gelten in der Barrierefreiheit als präsentational, ein `progressbar` darin wäre unsichtbar.
- „Pausiert“ wird nicht gesondert angezeigt (läuft nichts, kein Block); bei Bedarf `activitySummary` um `paused` erweitern.
- Manuelles Prüfprotokoll (Auftrag starten, Seiten wechseln) steht aus.
