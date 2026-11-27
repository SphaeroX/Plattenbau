# Task_09: Benennung & Ordnerstruktur

> ## ⚠️ PFLICHT – BEVOR DU IRGENDETWAS ANDERES TUST
>
> 1. **Lies als Allererstes die Datei `AGENTS.md` im übergeordneten Ordner `Roadmap/`** (von hier: `../AGENTS.md`) und befolge sie strikt.
> 2. **Deine allererste Aktion** ist, diese Datei in `RUN_Task_09.md` umzubenennen, um den Task als laufend zu markieren. Das passiert **noch bevor irgendein Code geschrieben** wird.

## Ziel

Aus dem bestätigten Zuordnungsplan erzeugt Plattenbau Jellyfin/Kodi-konforme Pfade und Dateinamen für Serien, Filme, Doppelfolgen und Extras, Windows-sicher und mit Kollisionsprüfung, und der Export schreibt die Dateien direkt dorthin.

## Kontext & Abhängigkeiten

- **Voraussetzung:** Task_08 archiviert.
- **Relevantes Vorwissen:** Zuordnungsplan (Task_08), Metadaten (Task_05/06). Jellyfin-Doku zu Benennung von Serien, Filmen und Extras.

## Umfang

**Gehört dazu:**

- Standardschema Serie: `<Ziel>/Serien/<Serie> (<Jahr>)/Season <SS>/<Serie> (<Jahr>) - S<SS>E<EE> - <Episodentitel>.<ext>`; Doppelfolge `S01E01-E02`; Staffel 0 = Specials.
- Standardschema Film: `<Ziel>/Filme/<Titel> (<Jahr>)/<Titel> (<Jahr>).<ext>`.
- Extras: Unterordner `extras`, `featurettes`, `behind the scenes`, `trailers` je nach Kategorie.
- Namensschema per Platzhalter-Vorlage konfigurierbar (z. B. `{serie} ({jahr}) - S{staffel:02}E{episode:02} - {titel}`); Ordnernamen für "Serien"/"Filme" einstellbar.
- Windows-sichere Namen: verbotene Zeichen (`<>:"/\|?*`), reservierte Namen (`CON`, `NUL` …), Punkte/Leerzeichen am Ende, Pfadlängen > 260 (Long-Path-Präfix oder Kürzung).
- Kollisionsprüfung: existierende Datei → Nachfrage (überspringen, überschreiben, umbenennen).

**Gehört nicht dazu:**

- NFO/Bilder (Task_10), Duplikaterkennung über Prüfsummen (Task_14), Einstellungsseite (Task_15) – Vorlage hier über Konfiguration.

## Umsetzungsschritte

1. [ ] Vorlagen-Engine für Namensschema testgetrieben implementieren.
2. [ ] Bereinigung für Windows-Dateinamen implementieren.
3. [ ] Pfadbildung für Serie, Film, Doppelfolge, Special, Extra implementieren.
4. [ ] Kollisionsprüfung und Auswahl in der GUI implementieren.
5. [ ] Export (Task_03/08) an die neuen Zielpfade anbinden; Vorschau der Zielpfade in der Zuordnungstabelle anzeigen.

## Tests

Alle Tests dieses Tasks werden permanent in `tests/` im Hauptverzeichnis des Projekts abgelegt (siehe `AGENTS.md`).

- Pfade für: normale Episode, Doppelfolge, Special (Staffel 0), Film, Extra – exakte Erwartungsstrings.
- Episodentitel mit Sonderzeichen (`Doctor Who: The Day of the Doctor`, `?`, `/`, Umlaute) ergeben gültige Namen; Umlaute bleiben erhalten.
- Reservierte Namen und überlange Pfade werden korrekt behandelt.
- Kollision erkannt; gewählte Strategie wird umgesetzt.
- Integrationstest: Export legt die Datei unter dem erwarteten Pfad an.

## Akzeptanzkriterien

Der Task gilt erst als fertig, wenn alle Punkte erfüllt und durch Tests oder einen konkreten Befehl belegt sind:

- [ ] Für Doctor Who (2005) S01E01 "Rose" entsteht exakt `Serien/Doctor Who (2005)/Season 01/Doctor Who (2005) - S01E01 - Rose.mkv` (Test).
- [ ] Kein erzeugter Name enthält unter Windows ungültige Zeichen (Test mit Zeichentabelle).
- [ ] Alle Tests grün.

## Offene Fragen / Annahmen

- **Stand nach Task_08:** Namen entstehen derzeit vorläufig in `export_plan` (`src-tauri/src/lib.rs`, Closure an `jobs_from_plan`). Dort die neue Benennung einsetzen; Eingaben: `PlanItem.assignment`, Serie/Film aus `session.selection`, Episodentitel aus `session.season`.
- **Stand nach Task_03:** `export::sanitize_component` ersetzt bereits verbotene Zeichen; `default_file_name` ist der vorläufige Name und wird hier abgelöst. Reservierte Namen, Punkte am Ende und Pfadlänge fehlen noch.
- **Annahme:** Ordnernamen "Serien" und "Filme" als Standard (deutsch); Jellyfin erkennt Bibliotheken unabhängig vom Namen.

## Notizen zu diesem Task

- Prüfprotokoll: 8 Benennungstests (`tests/naming.rs`) inkl. Akzeptanzbeispiel, Zeichentabelle 0–127, Pfadlänge, Vorlagen, Kollisionen; Ende-zu-Ende-Export auf den Jellyfin-Pfad (`tests/matching_export.rs::export_writes_to_the_jellyfin_path`); UI-Test für Zielpfad-Spalte. GUI-Durchklick folgt gebündelt nach Task_10.

## Abschluss-Checkliste

Reihenfolge und Details stehen in `AGENTS.md`, Abschnitt "Abschluss- und Archivierungs-Workflow".

- [x] Alle Akzeptanzkriterien erfüllt, Tests liegen permanent in `tests/` und laufen grün
- [x] Abschnitt "Erkenntnisse für Folge-Agenten" unten ausgefüllt
- [x] Folge-Tasks und `Roadmap/README.md` geprüft und bei Bedarf angepasst
- [x] Datei ohne `RUN_` nach `Roadmap/Archiv/` verschoben

## Erkenntnisse für Folge-Agenten

- **Umgesetzt (und Abweichungen vom Plan):** `plattenbau_core::naming`: `NamingConfig` (Vorlagen `{serie} ({jahr}) - S{staffel:02}E{episode:02} - {titel}` / `{titel} ({jahr})`, Ordner `Serien`/`Filme`; in `Settings.naming`), `MediaRef` (Serie/Film + Jahr), `item_path(root, cfg, media, item, episodes, ext)`, `render_template` (leere `()` und hängende ` -` werden entfernt; Doppelfolge `E04-E05`, Titel mit ` & ` verbunden), `validate_template`, `sanitize_file_name` (`:` → ` -`, `/\` → `-`, `?"` weg, `<>|*` → Leerzeichen, Punkte/Leerzeichen am Ende weg, reservierte Namen → `_`), Pfadlänge ≤ 240 Zeichen (Titel wird gekürzt), `resolve_collision` (`skip`/`overwrite`/`rename` → `name (2).mkv`). Specials liegen in `Season 00`. Extras: `featurettes`, `behind the scenes`, `trailers`, `extras` im Serien-/Filmordner. Tauri: `export_plan` nutzt jetzt `item_path` + Kollision und legt Ordner an (`run_jobs`), neuer Command `preview_targets`. GUI: Spalte „Datei im Archiv“ mit „existiert bereits“, Kollisionswahl bei vorhandenen Dateien.
- **Learnings & Stolpersteine:** Backslashes in Python-generierten TS-Dateien gehen leicht verloren (Regex `/[\/]/`, Pfad-Strings) – solche Stellen danach prüfen oder mit dem Edit-Tool schreiben.
- **Wichtige Entscheidungen und ihre Gründe:** Dateiendung wird von außen übergeben (`ext`) – Task_12 setzt `mp4` für MP4-Profile. „Season 00“ statt „Specials“-Ordner, weil Kodi und Jellyfin beides lesen und es konsistent zur Nummerierung ist.
- **Auswirkungen auf Folge-Tasks:** Task_10 legt NFO/Bilder neben `item_path(...)` ab (gleicher Basisname, `.nfo`/`-thumb.jpg`), Serienordner = Eltern von `Season XX`. Task_12: `ext` je Profil. Task_15: Vorlagen-Editor mit `validate_template` + Live-Vorschau über `render_template`.
- **Hinweise zu Tests und Befehlen:** `tests/naming.rs`, `tests/matching_export.rs`.
