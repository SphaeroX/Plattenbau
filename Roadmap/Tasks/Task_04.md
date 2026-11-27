# Task_04: Laufwerke & Disc-Erkennung

> ## ⚠️ PFLICHT – BEVOR DU IRGENDETWAS ANDERES TUST
>
> 1. **Lies als Allererstes die Datei `AGENTS.md` im übergeordneten Ordner `Roadmap/`** (von hier: `../AGENTS.md`) und befolge sie strikt.
> 2. **Deine allererste Aktion** ist, diese Datei in `RUN_Task_04.md` umzubenennen, um den Task als laufend zu markieren. Das passiert **noch bevor irgendein Code geschrieben** wird.

## Ziel

Plattenbau listet die optischen Laufwerke des Rechners, erkennt das Einlegen und Entnehmen einer Disc, liest den Disc-Namen (Volume-Label) und prüft, ob die Disc lesbar ist. Geschützte oder unlesbare Discs werden mit einer verständlichen Meldung abgewiesen. Ein Knopf wirft die Disc aus. Damit wird das Laufwerk neben dem Ordner zur zweiten Quelle.

## Kontext & Abhängigkeiten

- **Voraussetzung:** Task_02 archiviert (Task_03 sollte ebenfalls archiviert sein, da die Reihenfolge strikt ist).
- **Relevantes Vorwissen:** Analyse aus Task_02 (DVD-Quelle per `dvdvideo`-Demuxer, ggf. mit Laufwerkspfad statt Ordner). Kopierschutz-Hinweise in `Roadmap/README.md` unter "Auffälligkeiten & Details".

## Umfang

**Gehört dazu:**

- Laufwerksaufzählung unter Windows (z. B. `GetLogicalDrives` + `GetDriveTypeW == DRIVE_CDROM` über das `windows`-Crate).
- Volume-Label und Medium-vorhanden-Status lesen; Polling oder Geräte-Benachrichtigung für Einlegen/Entnehmen.
- Lesbarkeitsprüfung: Analyse versuchen; Fehlerbilder für verschlüsselte bzw. unlesbare Discs erkennen und in eine verständliche Meldung übersetzen ("Diese Disc ist kopiergeschützt und kann nicht verarbeitet werden").
- Auswerfen per Windows-API (`IOCTL_STORAGE_EJECT_MEDIA`).
- GUI: Quellauswahl "Laufwerk" oder "Ordner"; Laufwerksliste mit Disc-Name und Status.

**Gehört nicht dazu:**

- Jegliche Entschlüsselung oder Einbindung von Bibliotheken bzw. Werkzeugen zur Umgehung von Kopierschutz – ausdrücklich nicht erlaubt.
- Automatisches Auswerfen nach Fertigstellung (Task_15).

## Umsetzungsschritte

1. [ ] Plattformschicht für Laufwerke hinter einem Trait kapseln, damit Logik ohne echtes Laufwerk testbar ist.
2. [ ] Aufzählung, Label und Medium-Status implementieren.
3. [ ] Ereignis "Disc eingelegt/entnommen" implementieren und als Tauri-Event bereitstellen.
4. [ ] Lesbarkeitsprüfung mit Fehlerklassifikation implementieren (Fehlertexte von FFmpeg/libdvdread auswerten).
5. [ ] Auswerfen implementieren.
6. [ ] GUI um Laufwerksquelle erweitern; Analyse aus Task_02 für Laufwerke nutzen.
7. [ ] Manuelle Prüfung mit echtem Laufwerk durchführen und in den Notizen protokollieren.

## Tests

Alle Tests dieses Tasks werden permanent in `tests/` im Hauptverzeichnis des Projekts abgelegt (siehe `AGENTS.md`).

- Trait-Mock: Einlegen/Entnehmen erzeugt die richtigen Events; Label wird übernommen.
- Fehlerklassifikation mit gespeicherten Fehlertexten: geschützt / leer / unlesbar / OK.
- Vitest: Laufwerksliste zeigt Status und Meldung für geschützte Disc.
- Manuell (protokolliert): echte ungeschützte Disc wird gelistet und analysiert; kommerzielle Disc erzeugt die Schutzmeldung; Auswerfen funktioniert.

## Akzeptanzkriterien

Der Task gilt erst als fertig, wenn alle Punkte erfüllt und durch Tests oder einen konkreten Befehl belegt sind:

- [ ] Ein vorhandenes DVD-Laufwerk erscheint in der GUI mit Disc-Namen (manuelles Prüfprotokoll in den Notizen).
- [ ] Eine nicht lesbare/geschützte Disc führt zu einer verständlichen Meldung, nicht zu einem Absturz (Test der Klassifikation + Protokoll).
- [ ] Alle automatischen Tests grün, ohne dass ein Laufwerk vorhanden sein muss.

## Offene Fragen / Annahmen

- Ob der Nutzer ungeschützte Discs zum Testen hat, ist offen; sonst nur Ordner-Quellen und Klassifikationstests.
- Hat der Rechner kein internes Laufwerk, funktioniert ein USB-DVD-Laufwerk gleich (Annahme).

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
