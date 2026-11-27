# Task_13: Warteschlange

> ## ⚠️ PFLICHT – BEVOR DU IRGENDETWAS ANDERES TUST
>
> 1. **Lies als Allererstes die Datei `AGENTS.md` im übergeordneten Ordner `Roadmap/`** (von hier: `../AGENTS.md`) und befolge sie strikt.
> 2. **Deine allererste Aktion** ist, diese Datei in `RUN_Task_13.md` umzubenennen, um den Task als laufend zu markieren. Das passiert **noch bevor irgendein Code geschrieben** wird.

## Ziel

Mehrere Discs/Quellen können nacheinander in eine Warteschlange gestellt werden: Während ein Job kodiert, kann der Nutzer die nächste Disc einlesen, zuordnen und hinzufügen. Die GUI zeigt Status pro Job und gesamt; die Warteschlange übersteht einen Programmneustart und kann pausiert und fortgesetzt werden.

## Kontext & Abhängigkeiten

- **Voraussetzung:** Task_09 und Task_12 archiviert.
- **Relevantes Vorwissen:** Export-/Encode-Jobs (Task_03/12), Zuordnungsplan und Pfade (Task_08/09), NFO/Artwork (Task_10), Laufwerke (Task_04).

## Umfang

**Gehört dazu:**

- Job-Modell: Quelle, Zuordnungsplan, Profil, Spurenauswahl, Status (wartend, Einlesen, Kodieren, fertig, Fehler, abgebrochen), Fortschritt.
- Zweistufiger Ablauf je Job, wo nötig: Disc-Quelle zuerst verlustfrei in einen Arbeitsordner einlesen (damit die Disc schnell frei wird), dann aus dem Arbeitsordner kodieren; Ordnerquellen direkt.
- Scheduler: Einlesen (Laufwerk) und Kodieren laufen getrennt; konfigurierbare Anzahl paralleler Encodes (Standard 1).
- Persistenz (z. B. SQLite im App-Datenordner); beim Start werden unterbrochene Jobs erkannt und fortgesetzt bzw. neu gestartet.
- GUI: Warteschlangenansicht mit Reihenfolge ändern, Pausieren, Abbrechen, Entfernen, Gesamtfortschritt und Restzeit.

**Gehört nicht dazu:**

- Benachrichtigung und automatisches Auswerfen (Task_15), Prüfsummen/Temp-Dateien (Task_14).

## Umsetzungsschritte

1. [ ] Job-Modell und Zustandsautomat testgetrieben implementieren (erlaubte Übergänge).
2. [ ] Persistenz implementieren.
3. [ ] Scheduler mit getrennten Einlese- und Kodier-Slots implementieren.
4. [ ] Arbeitsordner-Logik (Ort konfigurierbar, Aufräumen nach Erfolg) implementieren.
5. [ ] Wiederaufnahme nach Neustart implementieren.
6. [ ] Warteschlangen-GUI bauen.
7. [ ] End-to-End-Test mit zwei Fixture-Quellen.

## Tests

Alle Tests dieses Tasks werden permanent in `tests/` im Hauptverzeichnis des Projekts abgelegt (siehe `AGENTS.md`).

- Zustandsautomat: ungültige Übergänge werden abgelehnt.
- Scheduler: Einlesen von Job 2 läuft parallel zu Kodieren von Job 1; maximal N Encodes gleichzeitig (mit gemockten Prozessen).
- Persistenz: nach simuliertem Neustart sind Jobs und Status wiederhergestellt; laufender Job wird erneut gestartet.
- Integrationstest: zwei Fixture-Quellen werden nacheinander vollständig archiviert.
- Vitest: Warteschlangenansicht zeigt Status, Pausieren sendet Command.

## Akzeptanzkriterien

Der Task gilt erst als fertig, wenn alle Punkte erfüllt und durch Tests oder einen konkreten Befehl belegt sind:

- [ ] Zwei Jobs laufen ohne Nutzereingriff durch; Ergebnisdateien liegen am Zielpfad (Integrationstest).
- [ ] Nach Beenden und Neustart der App erscheint die Warteschlange unverändert (Test).
- [ ] Alle Tests grün.

## Offene Fragen / Annahmen

- Ort und Größe des Arbeitsordners: Standard auf der internen Festplatte (schneller), änderbar – Annahme.

## Notizen zu diesem Task

Taskspezifische Informationen während der Arbeit hier festhalten. Taskübergreifendes gehört in `Roadmap/README.md`.

## Abschluss-Checkliste

Reihenfolge und Details stehen in `AGENTS.md`, Abschnitt "Abschluss- und Archivierungs-Workflow".

- [ ] Alle Akzeptanzkriterien erfüllt, Tests liegen permanent in `tests/` und laufen grün
- [ ] Abschnitt "Erkenntnisse für Folge-Agenten" unten ausgefüllt
- [ ] Folge-Tasks und `Roadmap/README.md` geprüft und bei Bedarf angepasst
- [ ] Datei ohne `RUN_` nach `Roadmap/Archiv/` verschoben

## Erkenntnisse für Folge-Agenten

<!-- ERKENNTNISSE-OFFEN: Vor der Archivierung ausfüllen und diese Zeile löschen. -->

Vor der Archivierung vom Agenten auszufüllen. Schreibe so, dass ein Agent, der diesen Task nie gesehen hat, davon bei späteren Tasks profitiert:

- **Umgesetzt (und Abweichungen vom Plan):**
- **Learnings & Stolpersteine:**
- **Wichtige Entscheidungen und ihre Gründe:**
- **Auswirkungen auf Folge-Tasks:**
- **Hinweise zu Tests und Befehlen:**
