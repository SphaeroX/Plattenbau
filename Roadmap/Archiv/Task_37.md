# Task_37 – „Neue Disc“: Hauptweg hervorheben, Direktexport klar benennen

## Ziel

Auf der Seite „Neue Disc“ ist der Hauptweg eindeutig: „Weiter: Serie oder Film
erkennen“ steht rechts als gelber Hauptknopf. Der direkte verlustfreie Export
bleibt erhalten, ist aber zweitrangig und so benannt, dass klar ist: Rohmaterial,
ohne Umwandlung und ohne Benennung nach Serie/Film.

## Hintergrund

- Nutzernotiz (2026-12-03): Der Knopf „Verlustfrei exportieren“ neben „Weiter:
  Serie erkennen“ ist verwirrend. Entscheidung des Nutzers: drin lassen, aber
  Knöpfe tauschen; Weiter nach rechts und gelb, weil das das Hauptanliegen ist.
- Heute (`src/lib/pages/NewDisc.svelte`, Footer): links `.secondary`
  „Weiter: Serie erkennen“, rechts `.primary` (gelb, `--ac`)
  „Verlustfrei exportieren (n)“.

## Abhängigkeiten

- Task_35 (Wortlaut „Serie oder Film erkennen“ passt dann zur Erkennung).

## Umsetzung (TDD)

1. Vitest zuerst: Reihenfolge und Klassen der Footer-Knöpfe, Beschriftungen.
2. Rechts, `.primary`: „Weiter: Serie oder Film erkennen“ (aktiv, sobald eine
   Analyse vorliegt).
3. Links, `.secondary`: „Rohmaterial exportieren (n)“ mit kurzer Erklärung
   darunter oder als `title`/Hinweis: „Verlustfrei, ohne Umwandlung, Dateien
   nach Titelnummer benannt.“ (Wortlaut mit dem Nutzer abstimmen; Alternative
   „Direkt verlustfrei exportieren“.)
4. Zielordner-Pflicht nur noch für den Direktexport anzeigen/prüfen, falls der
   Hauptweg ihn erst später braucht (prüfen, nichts verschlechtern).
5. Doku: `docs/design.md` (Knopf-Hierarchie auf „Neue Disc“).

## Tests

- `tests/ui/NewDisc*.test.ts`: Hauptknopf rechts und `primary`, Direktexport
  `secondary` mit neuer Beschriftung und Zähler, Deaktivierungslogik unverändert
  (bestehende Tests bleiben unverändert grün).

## Manuelles Prüfprotokoll

- App starten, Disc/Ordner analysieren, Optik hell/dunkel prüfen.

## Erkenntnisse für Folge-Agenten

- Wortlaut: „Rohmaterial exportieren (n)“, Unterzeile „Verlustfrei exportieren, ohne Umwandlung, nach Titelnummer benannt“. Die Unterzeile ist zugleich nötig, weil `tests/ui/NewDiscBluray.test.ts` den Knopf über `/Verlustfrei exportieren/` findet (bestehende Tests nicht ändern).
- Zielordner: „Weiter“ brauchte schon vorher nur die Analyse; der Zielordner gilt weiter nur für den Direktexport. Das Feld bleibt sichtbar (die Ausgabe-Seite nutzt `session.targetDir` später ebenfalls) – nichts verschlechtert.
- `docs/design/Main.dc.html` hatte „Weiter“ schon als Hauptknopf; nur der Wortlaut wurde angepasst.
- Manuell offen: Optik hell/dunkel in der laufenden App ansehen.
