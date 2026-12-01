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
- Externe Programme (FFmpeg) nur über die Prozess-Abstraktion aufrufen; in der Tauri-Schicht immer über `crate::runner(app)`, damit der Aufruf in der Protokolldatei landet.

## Best Practices (projektspezifisch)

- **Kopierschutz:** CSS wird mit libdvdcss entschlüsselt (im FFmpeg-Build statisch bzw. als Sidecar-DLL). Ausweichmethoden `key`/`title` und DLL-Erkennung zentral in `plattenbau_core::dvd`; Fehlklassifikation in `classify_read_error`. Scheitert die Entschlüsselung, verständlich melden.
- **Archivdateien:** nie direkt unter dem Endnamen schreiben (Temp-Datei + Umbenennen); bestehende Archivdateien nie ohne Nachfrage überschreiben.
- **Secrets:** API-Schlüssel nie loggen, nie committen.
- **Externe APIs:** Ratenlimits einhalten, Antworten cachen, TMDB-Attribution in der App zeigen.
- **Fehlermeldungen** für den Nutzer verständlich auf Deutsch; technische Details ins Job-Protokoll und in die Protokolldatei (`crate::log(app, …)`, Englisch, nie API-Schlüssel).
- **Laufwerk:** nie zwei Leser gleichzeitig auf dieselbe Disc lassen (siehe „Ein Leser pro Disc“ in `docs/architecture.md`).
- **Warteschlange:** Jobs nur über `queue::claim` starten und den Status eines Jobs nie von einem Lauf aus ändern, dem der Job nicht mehr gehört (Abbrechen + Erneut).

## Git

- Commit-Nachrichten: Conventional Commits (`feat:`, `fix:`, `test:`, `docs:`, `chore:`, `refactor:`).
- Branch: `main`; Arbeit an Roadmap-Tasks optional auf `task/NN-kurzname`.

---

Pflege: Bei neuen Konventionen oder Komponenten diese Datei sofort aktualisieren.
