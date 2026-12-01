# Task_27 – DVD-Strukturschutz (ARccOS, PuppetLock, RipGuard) tolerieren

## Ziel

DVDs mit absichtlich beschädigten Sektoren oder manipulierten Zellstrukturen
lassen sich archivieren. Plattenbau erkennt den Strukturschutz, liest mit
Fehlertoleranz weiter, überspringt defekte Stellen und warnt sichtbar, statt den
Titel als „unlesbar“ abzutun.

## Hintergrund

- ARccOS, PuppetLock und RipGuard legen unter anderem unlesbare Sektoren in
  VTS-Bereiche, überlappende Zellen und falsche Dateigrößen. Ein normaler
  DVD-Player blendet das aus; FFmpeg/libdvdread bricht ab.
- `-err_detect ignore_err` und `-fflags +discardcorrupt` (beide vor `-i`)
  lassen den Demuxer beschädigte Pakete verwerfen und weiterlaufen.
- Die vorhandene CSS-Retry-Kette (Standard → `key` → `title`) behandelt
  Entschlüsselung, nicht Strukturschäden. Beides muss getrennt bleiben.
- `classify_read_error` kennt bisher nur `CopyProtected`, `NoMedia`,
  `Unreadable`. Ohne eigene Klasse würde jeder Kratzer als Strukturschutz
  gelten.
- Der Nutzer muss wissen, dass ein solcher Titel Lücken haben kann; stilles
  „Erfolg“ wäre falsch.

## Abhängigkeiten

- Task_17 (DVD-Retry, `CommandSpec.env`, unlesbare Titel).

## Umsetzung (TDD)

1. `drives::ReadIssue::StructuralProtection` ergänzen (vor `Unreadable`), mit
   eigener Meldung („Die Disc nutzt einen DVD-Strukturschutz …“).
   `classify_read_error`:
   - Marker `md5 mismatch`, `arccos`, `puppetlock`, `ripguard`, `bad sector`,
     `uncorrectable`, `sector read error`, `error while decoding`.
   - `md5 mismatch` oder mindestens 3 Treffer derselben/verschiedener Marker →
     `StructuralProtection`; einzelne `read error` bleiben `Unreadable`.
   - `CopyProtected`-Marker und `NoMedia` behalten Vorrang.
2. Neue DVD-Retry-Stufe `DvdRetry::FaultTolerant` in `dvd` (nicht als
   `CssMethod`, damit die Semantik klar bleibt): liefert die Zusatzargumente
   `-err_detect ignore_err -fflags +discardcorrupt` und wird nach dem letzten
   CSS-Verfahren versucht.
3. `probe_title` für `DvdTitle`: Retry-Reihenfolge Standard → `key` → `title` →
   fehlertolerant. Gelingt die fehlertolerante Stufe, wird der Titel mit
   `structural_risk = true` und Warnung übernommen; der Grund nennt die
   übersprungenen Fehler. Gelingt sie nicht, bleibt es bei unlesbar.
4. Export/Staging/Queue: bei `structural_risk` die Zusatzargumente vor `-i`
   setzen, damit nicht mitten im Lauf abgebrochen wird. Kein Flag bei
   unauffälligen Titeln (Performance, saubere Ausgabe).
5. `unreadable_reason` um `StructuralProtection` ergänzen; Warnung:
   „Strukturschutz erkannt (ARccOS/…): N beschädigte Stellen werden
   übersprungen; der Titel kann Lücken haben.“
6. `DvdInfo`/`SourceAnalysis` trägt `structural_protection: bool`; die GUI
   zeigt es im Analyse-Kopf neben Disc-Art/MKB (Muster aus Task_26:
   `<dl class="disc">` in `NewDisc.svelte`, Werte als Klartext, Warnungen als
   `role="alert"`). `TitleTable.svelte` bleibt unverändert; der neue Zustand
   gehört in den Kopf, nicht in jede Zeile.
7. Doku: Kopierschutzabschnitte in `docs/conventions.md`, README und
   `docs/project-brief.md` ergänzen.

## Tests

- `tests/drives.rs`: alle Marker, Einzelkratzer bleibt `Unreadable`,
  `md5 mismatch` sofort `StructuralProtection`, Vorrang von CSS/NoMedia,
  Meldungstext.
- `tests/dvd_structural.rs`: Retry-Reihenfolge inkl. fehlertolerant,
  Argumentreihenfolge `-err_detect`/`-fflags` vor `-i`, Erfolg nach
  fehlertolerantem Versuch, `structural_risk` + Warnung, Export setzt Flags nur
  bei Risiko, kompletter Fehlschlag.
- `tests/dvd_css.rs` bleibt unverändert grün.
- `tests/unreadable_titles.rs`: neuer Grund erscheint in der Liste, Titel bleibt
  manuell benennbar.

## Manuelles Prüfprotokoll

1. ARccOS-DVD einlesen → Warnung „Strukturschutz“, Titel trotzdem gelistet.
2. Titel exportieren → Datei spielbar, Lücken nur an den geschützten Stellen.
3. Unauffällige DVD → keine Warnung, keine Zusatzflags im Protokoll.
4. Zerkratzte DVD ohne Strukturschutz → weiterhin `Unreadable`, kein
   Fehlalarm.
5. Komplett unlesbarer Strukturschutz-Titel → Meldung, kein hängender Job.

## Risiken und Alternativen

- Fehlertoleranz kann Bildfehler in die Datei schreiben. Deshalb nur bei
  Erkennung und mit Warnung.
- `ignore_err` kann bei stark beschädigten Discs lange laufen. Fortschritt und
  Abbruch bleiben aktiv.
- Alternative: betroffene Zellen anhand der IFO-Karte gezielt überspringen.
  Aufwendig; erst bei Bedarf.
- PuppetLock betrifft teils die IFO selbst. Bleibt die Analyse dann stehen,
  greift die bestehende unlesbare-Behandlung.

## Erkenntnisse für Folge-Agenten

- `md5 mismatch` allein genügt; alle anderen Marker brauchen drei Treffer im
  selben stderr. `NoMedia` und `CopyProtected` werden vorher geprüft, damit
  Kratzer und Entschlüsselungsfehler ihre Klasse behalten.
- `classify_read_error` liefert nur eine Klasse. Für den Retry braucht es
  zusätzlich `has_structural_markers`, sonst geht das Struktursignal verloren,
  sobald Entschlüsselungsmarker im selben Fehler stehen.
- Die fehlertolerante Stufe ist `DvdRetry::FaultTolerant` (kein `CssMethod`),
  damit `Title.css_method` weiterhin nur die echte Entschlüsselungsmethode nennt
  und Exporte die Umgebung nicht mit „faultTolerant“ belegen.
- Ein einzelner Strukturschutztitel, der auch fehlertolerant scheitert, gibt
  `SourceError::StructuralProtection` zurück; bei mindestens einem lesbaren
  Titel bleibt es bei `unreadable` plus Warnung. Das ist die gleiche Logik wie
  bei `CopyProtected`.
- `input_with_range` ist die einzige Stelle für Eingabezusätze; die Toleranz
  muss **vor** `-ss` und `-i` stehen, sonst greift sie nicht als Input-Option.
- Tests mit mehreren Titeln: `flag_titles` wählt gleich lange Doubletten ab.
  Für Aussagen über die Episodennummerierung den Titel im Test wieder
  `selected = true` setzen.
- `structural_protection` landet bewusst nur im Analyse-Kopf, nicht pro Zeile;
  die Warnliste nennt den betroffenen Titel bereits im Klartext.
