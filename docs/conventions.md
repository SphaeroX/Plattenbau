# Namenskonventionen und Best Practices

> Wann lesen: bei Benennung, Dateiorganisation, Commits und beim Anlegen neuer Komponenten.

## Namenskonventionen

- Rust: Module/Dateien `snake_case`, Typen `PascalCase`, Funktionen/Variablen `snake_case`.
- Svelte-Komponenten: `PascalCase.svelte`; TypeScript-Dateien `camelCase.ts`.
- Tauri-Commands: `snake_case`-Verben, z. B. `analyze_source`, `export_titles`; Events `kebab-case`, z. B. `export-progress`.
- Tests: siehe `docs/testing.md`.

## Struktur und Organisation

- Neue Fachlogik gehört in den Core, nie in `src-tauri/` oder ins Frontend.
- Jede Metadatenquelle ist eine eigene Implementierung des Provider-Traits; neue Quellen ergänzen, bestehende nicht umbauen.
- Externe Programme (FFmpeg) nur über die Prozess-Abstraktion aufrufen.

## Best Practices (projektspezifisch)

- **Kopierschutz:** CSS wird mit libdvdcss entschlüsselt (im FFmpeg-Build statisch bzw. als Sidecar-DLL). Ausweichmethoden `key`/`title`, DLL-Erkennung und die fehlertolerante Stufe (`-err_detect ignore_err -fflags +discardcorrupt`) zentral in `plattenbau_core::dvd`; Fehlklassifikation in `classify_read_error`. DVD-Strukturschutz (ARccOS/PuppetLock/RipGuard) wird erst nach den CSS-Verfahren versucht und markiert Titel als `structural_risk`; Exporte setzen die Toleranz nur dann. Scheitert die Entschlüsselung, verständlich melden.
- **Lesefehler (Kratzer):** FFmpeg endet nach „Error during demuxing“ mit Exit-Code 0. `export::run_ffmpeg_with_progress` prüft deshalb stderr mit `has_read_error` und meldet `ExportError::ReadError` (Text beginnt mit `READ_ERROR_PREFIX`, nennt die Stelle); eine abgeschnittene Datei gilt nie als fertig. Die Warteschlange markiert solche Jobs als `rescuable` und bietet „Mit Lücken retten“ an (`Job.rescue`); der Rettungsexport (`plattenbau_core::rescue`) meldet fehlende Stellen immer als Hinweis, nie stillschweigend. Teilstücke heißen `<ziel>.rNN.part` und werden bei Fehler/Abbruch gelöscht. Die sektorgenaue Rettung (`Job.rescue_sectors`) schreibt ihr Abbild bewusst **ohne** `.part` (`job-<id>/item-<n>.vob` bzw. `item-<n>.bd/`, Mapfile `*.map.json`), damit ein Abbruch fortsetzbar bleibt; nach erfolgreichem Export wird es gelöscht, unlesbare Sektoren stehen immer als Hinweis am Job.
- **Blu-ray:** Erkennung, Playlists, Fähigkeiten, KEYDB, BD+, Verschleierung und Backends ausschließlich in `plattenbau_core::bluray`; Entschlüsselung nur über FFmpegs `bluray:`-Protokoll. DLL-Pfade über die `PATH`-Hilfe, Konfiguration in `%APPDATA%\aacs`/`%APPDATA%\bdplus`. Disc-IDs dürfen geloggt werden, Schlüssel nicht. Fähigkeitsstufen nie überschätzen; fehlende Schlüssel/Material sind kein App-Fehler. Hintergrund: `docs/bluray.md`.
- **Secrets:** API-Schlüssel und AACS-Schlüssel nie loggen, nie committen. KEYDB und DLLs nicht ins Repo (nur Skripte, Prüfsummen, Lizenzen).
- **Archivdateien:** nie direkt unter dem Endnamen schreiben (Temp-Datei + Umbenennen); bestehende Archivdateien nie ohne Nachfrage überschreiben.
- **Serien-/Filmordner:** Vor dem Anlegen sucht `naming::find_media_folder` unter `Serien`/`Filme` einen vorhandenen Ordner – zuerst über eine Anbieter-ID in dessen NFO (`<uniqueid>`), sonst über den Namen ohne Jahr (nur bei genau einem Treffer und wenn kein NFO eine andere ID desselben Anbieters nennt). So landen weitere Staffeln im selben Ordner, auch wenn Anbieter oder Jahr abweichen. Das Feld „Zielordner“ auf der Zuordnungsseite (`session.mediaDir`) zeigt den gefundenen Ordner und lässt ihn überschreiben: Name unter `Serien`/`Filme` oder absoluter Pfad, leer = Standardname (`naming::resolve_media_folder`). Die Dateinamen folgen weiter dem Namensschema. Das Jahr im Standard-Ordnernamen ist abschaltbar (`NamingConfig.folder_year`, Einstellung „Jahr im Serien- und Filmordner“, Standard an; alte Einstellungsdateien ohne das Feld behalten das Jahr).
- **Archiv-Ordner:** Der gewählte Archiv-Ordner muss existieren (`archive::require_target_root`), er wird nie angelegt. Er ist zwischen Sitzungen gemerkt, und eine andere Festplatte kann denselben Laufwerksbuchstaben bekommen; stilles Anlegen würde dort den alten Pfad nachbauen. Darunter legt die App nur die Ordner des Namensschemas an (`archive::create_dirs`) und entfernt sie wieder, wenn der Lauf scheitert oder abgebrochen wird und sie leer geblieben sind (`archive::remove_empty_dirs`). Die App durchsucht keine Laufwerke: gelesen wird nur die gewählte Quelle, geschrieben nur unter dem Archiv-Ordner bzw. einem vom Nutzer eingetippten absoluten Zielordner (inkl. des versteckten Arbeitsordners `.plattenbau-arbeit`, siehe `docs/architecture.md`), im Arbeitsordner und in den App-Daten.
- **Secrets:** API-Schlüssel nie loggen, nie committen.
- **Externe APIs:** Ratenlimits einhalten, Antworten cachen, TMDB-Attribution in der App zeigen.
- **Fehlermeldungen** für den Nutzer verständlich auf Deutsch; technische Details ins Job-Protokoll.

## Git

- Commit-Nachrichten: Conventional Commits (`feat:`, `fix:`, `test:`, `docs:`, `chore:`, `refactor:`).
- Branch: `main`; Arbeit an Roadmap-Tasks optional auf `task/NN-kurzname`.

---

Pflege: Bei neuen Konventionen oder Komponenten diese Datei sofort aktualisieren.
