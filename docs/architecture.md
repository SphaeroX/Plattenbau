# Tech-Stack und Architektur

> Wann lesen: vor Strukturänderungen, neuen Komponenten, neuen Abhängigkeiten.

## Tech-Stack

- Sprache/Runtime: Rust stable (Pin über `rust-toolchain.toml`, Target `x86_64-pc-windows-msvc`), Edition 2024.
- Desktop-Hülle: Tauri v2 (WebView2 unter Windows).
- Frontend: Svelte + TypeScript, gebaut mit Vite; Node ≥ 26, Paketmanager npm.
- Video: FFmpeg/ffprobe als externe Prozesse (Tauri-Sidecar, `externalBin`). Ziel: FFmpeg ≥ 7.1 mit `dvdvideo`-Demuxer (libdvdnav/libdvdread). **Nie** libdvdcss oder andere Kopierschutz-Umgehung einbinden.
- Metadaten: TMDB (Hauptquelle), TVmaze (Fallback, ohne Key), Fanart.tv (optional). Kein kostenpflichtiger Dienst.
- Datenhaltung: lokal im App-Datenordner (Einstellungen, Metadaten-Cache, Warteschlange); das Archiv selbst sind Dateien auf dem Ziel-Laufwerk.

## Architektur

- **Core-Library** (`plattenbau-core`): gesamte Fachlogik – Quellanalyse, Metadaten-Provider, Episodenzuordnung, Benennung, NFO, Befehlsaufbau für FFmpeg, Warteschlange. Keine Abhängigkeit zu Tauri.
- **Tauri-App** (`src-tauri/`): dünne Schicht aus Commands und Events, die den Core aufruft. Keine Fachlogik.
- **Frontend** (`src/`): Svelte-Oberfläche, spricht nur über Tauri-Commands/Events mit dem Kern.
- **Grenzen hinter Traits:** externe Prozesse (FFmpeg), HTTP (Metadaten-Provider), Laufwerke/Windows-APIs, Dateisystem-Abfragen (freier Speicher). Grund: Tests laufen ohne Internet, Laufwerk und echte FFmpeg-Seiteneffekte.
- **Reine Funktionen bevorzugen** für Befehlsaufbau, Parser, Zuordnung und Benennung – dort liegt das meiste Risiko, und so ist es direkt testbar.
- Die Projektwurzel ist ein Cargo-Paket (Workspace-Root), damit Integrationstests in `tests/` im Hauptverzeichnis liegen.

## Umgebung

- Rust ausschließlich über rustup mit `rust-toolchain.toml`; Komponenten `rustfmt`, `clippy`.
- JavaScript-Abhängigkeiten ausschließlich mit `npm`; `package-lock.json` wird versioniert.
- FFmpeg-Binaries liegen lokal in `src-tauri/binaries/` (ignoriert) bzw. werden per Pfad konfiguriert; nie global voraussetzen.
- API-Schlüssel nie im Repo; nur lokal (Einstellungen bzw. `.env`, ignoriert).

## Erster Implementierungsschritt

Nicht ausgeführt, gehört zu `Roadmap/Tasks/Task_01.md`: Tauri-v2-Gerüst mit Svelte-TS-Template erzeugen (z. B. `npm create tauri-app@latest`), anschließend Root-`Cargo.toml` als Workspace mit Root-Paket und Crate `plattenbau-core` anlegen. Das bestehende `package.json` und die Konfigurationsdateien werden dabei zusammengeführt, nicht überschrieben. ESLint (`eslint-plugin-svelte`) und `svelte-check` samt npm-Skripten `lint` und `check` ergänzen.

## Design

Visueller Entwurf und Gestaltungsregeln der Oberfläche: `docs/design.md`.

## Offene Entscheidungen

- Konkrete FFmpeg-Windows-Build (Quelle, Lizenz GPL/LGPL, `dvdvideo` enthalten?) – klärt Task_01.
- Speicherort der API-Schlüssel (Konfigurationsdatei vs. Windows Credential Manager) – klärt Task_15.

---

Pflege: Bei Änderungen an Stack oder Architektur diese Datei sofort aktualisieren.
