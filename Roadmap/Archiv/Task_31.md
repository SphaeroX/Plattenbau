# Task_31 – Laufende Hintergrund-Entschlüsseler erkennen und nutzen

## Ziel

Erkennt Plattenbau einen aktiven Hintergrund-Entschlüsseler (AnyDVD HD, DVDFab
Passkey, Xreveal), sagt es das und nutzt die dadurch transparent lesbaren
Dateien als Rückfall, wenn der eigene Schlüsselweg nicht greift. Ohne solch ein
Programm bleibt alles unverändert.

## Hintergrund

- AnyDVD/Passkey/Xreveal hängen sich zwischen Dateisystem und Disc und machen
  geschützte Discs für alle Programme lesbar; sie liefern teils `disc.inf`
  (Playlist-Hinweis, Task_25).
- Plattenbau soll sie nicht ersetzen, aber auch nicht ignorieren: Wer eines
  besitzt, erwartet, dass es wirkt.
- Ein eigener Kernel-/UDF-Filter ist zu aufwendig. Erkennung und Zusammenarbeit
  genügen.
- Transparenter Zugriff heißt: `BDMV/STREAM/*.m2ts` sind bereits entschlüsselt.
  Dann kann Plattenbau die Segmente der gewählten Playlist direkt
  hintereinander lesen. Kapitelmarken gehen dabei verloren; Laufzeit bleibt.
- Ohne Erkennung darf der Rückfall nicht greifen, sonst entstehen auf normalen
  Systemen falsche Treffer.

## Abhängigkeiten

- Task_21 (Segmentkarten), Task_23 (Fehlerbilder), Task_25 (`disc.inf`).
- Unabhängig von Task_29/30 nutzbar. Die MakeMKV-Erkennung aus Task_29
  (`bluray_backend`) bleibt unberührt; ein laufender Hintergrund-Entschlüsseler
  ist nur ein zusätzlicher Hinweis, keine Backend-Umschaltung.

## Umsetzung (TDD)

1. `platform`-nahe Hilfsfunktion `drives::running_decrypters(runner)`:
   - `tasklist /fo csv /nh` ausführen, Prozessnamen case-insensitiv gegen
     `anydvd.exe`, `passkey*.exe` (alle Varianten), `xreveal*.exe`,
     `dvdfab*.exe` prüfen.
   - `Decrypter { kind, process }`; `kind` als Enum mit Klartext.
   - Fehler von `tasklist` → leere Liste, nie Analyseabbruch.
2. Status: `bluray_status` meldet aktive Entschlüsseler und `disc.inf` im
   Wurzelordner. Hinweis: „Ein Hintergrund-Entschlüsseler ist aktiv. Plattenbau
   nutzt zuerst den eigenen Weg; bei fehlendem Schlüssel kann transparent
   gelesen werden.“
3. Transparenter Rückfall:
   - Nur wenn ein Entschlüsseler aktiv ist **und** ein direkter Probelauf des
     ersten Segments der Playlist erfolgreich ist (kleiner ffprobe auf die
     `.m2ts`, ohne `bluray:`).
   - Neues `TitleInput::BluraySegments { files: Vec<PathBuf> }`; `input_args`
     erzeugt `concat:` mit `|`-getrennten, korrekt maskierten Pfaden; bei
     Dateinamen mit `|` wird auf den concat-Demuxer mit Listendatei
     ausgewichen (`-f concat -safe 0 -i liste.txt`).
   - Analyse nutzt diesen Weg nur, wenn `bluray:` mit `MissingKey` scheitert;
     Export/Staging/Queue übernehmen das gespeicherte `TitleInput`.
   - Kapitel: vorhandene Marken werden auf Segmentgrenzen abgebildet, sonst
     `chapters = []` mit Hinweis. Laufzeit aus Segmentgrößen/ffprobe.
4. Sicherheit: Der Rückfall wird verworfen, sobald ein Segment nicht lesbar ist;
   dann bleibt es bei der normalen Meldung. Nie halb entschlüsselte Dateien als
   Erfolg ausgeben.
5. `disc.inf`-Playlists fließen in Task_25 ein (Vorrang vor Heuristik).
6. GUI (Task_26-Muster): Statuszeile, Warnhinweis, klickbarer „Transparent
   lesen“-Vorschlag nach `MissingKey`, `disc.inf`-Quelle sichtbar.
7. Doku: Zusammenspiel, Grenzen (Kapitel, kein UHD-Bus-Encryption-Vorteil),
   keine Lizenzabhängigkeit.

## Tests

- `tests/decrypter.rs` (9): Prozessnamen-Matching (Groß-/Kleinschreibung, mehrere,
  fremde Prozesse), `tasklist`-Fehler, Statusfelder, `disc.inf`-Erkennung nur in
  der Wurzel.
- `tests/bluray_transparent.rs` (7): Rückfall nur bei aktivem Prozess + lesbarem
  Segment; sonst normale Meldung; Segment-`concat:`-Argumente; `|`-Sonderfall
  mit Listendatei; Kapitel leer + Hinweis; ein defektes Segment verwirft den
  Rückfall; `BluraySegments` übersteht die Warteschlange.
- `tests/ui/BlurayStatus.test.ts` (+2): aktiver Entschlüsseler sichtbar,
  `disc.inf`-Chip an der letzten Disc.
- `tests/ui/NewDiscBluray.test.ts` (+2): Vorschlag „Transparent lesen“ nach
  fehlendem Schlüssel, `disc.inf`-Chip am Disc-Kopf.
- `tests/ui/TitleTableBluray.test.ts` (+1): Chip „Transparent“ an der Zeile.
- Ohne `tasklist`/Prozess bleibt alles grün (Fake-Runner).

## Manuelles Prüfprotokoll

1. Ohne Entschlüsseler → Status „keiner“, kein Verhaltensunterschied.
2. Xreveal/Passkey starten, Blu-ray ohne KEYDB einlegen → Hinweis; Vorschlag
   „transparent lesen“; Analyse und Export gelingen.
3. Kapitel prüfen: entweder an Segmentgrenzen oder leer mit Hinweis.
4. Entschlüsseler beenden, erneut analysieren → wieder normale Meldung.
5. `disc.inf` im Wurzelordner → richtige Playlist wird bevorzugt.
6. Segment mitten im Film temporär unlesbar machen → Rückfall wird verworfen,
   keine halbe Datei.

## Risiken und Alternativen

- Prozessnamen können sich ändern. Matching über Präfixe und Statusanzeige;
  Pflege ist billig.
- Transparenter Modus kann bei falscher Playlist die falsche Fassung lesen –
  Task_25-Auswahl gilt weiter.
- Kapitelverlust ist ein echter Nachteil; deshalb nur Rückfall, nicht Standard.
- Alternative: nur warnen, nicht nutzen. Verworfen, weil der Nutzen groß und
  der Aufwand klein ist.

## Erkenntnisse für Folge-Agenten

- `tasklist /fo csv /nh` liefert den Prozessnamen als erstes Feld. `parse_tasklist`
  nimmt gequotete und ungequotete Zeilen, matcht case-insensitiv exakt
  `anydvd.exe` bzw. Präfixe `passkey`, `xreveal`, `dvdfab`; alles andere fällt weg.
  `running` prüft `success()` und schluckt jeden Fehler zu einer leeren Liste.
- Der Hinweis hängt an `BlurayStatus::with_decrypters`; er wird nur bei
  mindestens einem Treffer gesetzt. `DiscStatus.disc_inf` kommt aus
  `bluray::decrypter::has_disc_inf(root)` und meint ausschließlich die
  Disc-Wurzel, nie `BDMV/disc.inf`.
- Der Rückfall läuft **vor** dem MakeMKV-Ausweichweg, aber nur bei
  `MissingKey`, Ordnerquelle, nichtleerer `options.decrypters` und lesbarem
  ersten Segment. Danach zählt jedes fehlende Segment als unlesbarer Titel;
  scheitert der erste Titel komplett, gibt es `None` und die normale Meldung.
- Beim Übernehmen müssen die alten unlesbaren Einträge der nun lesbaren Titel
  per `retain` entfernt werden (nicht `unreadable` leeren – Playlist-Parsefehler
  sollen bleiben), `needs_key` wird zurückgesetzt.
- `TitleInput::BluraySegments` nutzt `concat:` mit `|`-Trennung. Enthält ein Pfad
  `|`, schreibt `input_args` die Datei `plattenbau.concat.txt` neben das erste
  Segment und liefert `-f concat -safe 0 -i <liste>`; der Schreibvorgang ist eine
  bewusste Nebenwirkung von `input_args`. Auf Windows können Dateinamen kein `|`
  enthalten, der Weg bleibt trotzdem für andere Quellen nötig und getestet.
- `segment_files` dedupliziert nur direkt aufeinanderfolgende Clips und verlangt,
  dass jede Datei existiert; ein einziges fehlendes Segment entfernt den Titel.
  Kapitel werden nach dem transparenten Probe geleert, `Title.transparent`
  markiert den Weg.
- Neue Pflichtfelder in `BlurayStatus`/`DiscStatus` ziehen alle UI-Fixtures mit.
  Svelte prüft `.length` auf `decrypters`, also `decrypters: []` überall ergänzen.
- Transparente Titel tragen in der Tabelle den Chip „Transparent“ mit
  `--info-soft`; das Kennzeichen sitzt neben BD+-Risiko und vor dem Merken-Knopf.
- Der Rückfall hilft nicht gegen UHD-Bus-Encryption und ersetzt kein Backend;
  `bluray_backend` bleibt unverändert.
