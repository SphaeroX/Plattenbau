# Plattenbau

Windows-Desktopprogramm zum Archivieren einer privaten DVD- und Blu-ray-Sammlung: Titel analysieren, Metadaten aus TMDB/TVmaze/Fanart.tv holen, Episoden zuordnen, Jellyfin-gerecht benennen und per FFmpeg als MKV/H.265/H.264 auf eine externe Festplatte schreiben. Stack: Rust (Core-Library) + Tauri v2 + Svelte/TypeScript.

## Oberste Regeln

1. **Test-Driven Development ist Pflicht.** Immer zuerst einen fehlschlagenden Test schreiben (Rust: `cargo test`, Frontend: Vitest), dann den minimalen Code, dann refaktorieren (Red, Green, Refactor). Kein Produktivcode ohne vorher fehlschlagenden Test. Bugfixes beginnen mit einem Test, der den Fehler reproduziert.
   - Bestehende Tests nie ändern, löschen oder abschwächen, um Grün zu erreichen. Schlägt ein Test fehl, wird die Implementierung korrigiert. Ist der Test selbst falsch: begründen und Freigabe einholen.
   - Reparaturbudget: höchstens 3 Versuche pro fehlschlagendem Test, danach anhalten und berichten (welche Tests, was versucht, Vermutung zur Ursache).
   - Zuerst die Tests ausführen, die zur Änderung gehören (Zuordnung in `docs/testing.md`); die komplette Suite bei gemeinsam genutztem Code und vor Abschluss eines Roadmap-Tasks.
   - Tests setzen nie Internet, ein echtes optisches Laufwerk, eine bestimmte GPU oder echte API-Schlüssel voraus.
2. **Dokumentation aktuell halten.** Ändert sich Tech-Stack, Architektur, Konventionen, Code-Style, Design oder Testing, aktualisiere sofort im selben Arbeitsschritt die passende Datei in `docs/`. Eine Aufgabe ist erst erledigt, wenn `docs/` stimmt.
3. **Umgebung:** Rust nur über rustup gemäß `rust-toolchain.toml`; JavaScript-Pakete nur mit `npm` (kein yarn/pnpm). FFmpeg nie global voraussetzen, sondern über den konfigurierten Sidecar-Pfad.
4. **Kopierschutz wird entschlüsselt.** libdvdcss gehört dazu (im FFmpeg-Build statisch bzw. als mitgelieferte `libdvdcss-2.dll`); geschützte Discs werden verarbeitet, nicht nur erkannt. Für Blu-ray kommen libbluray (im FFmpeg-Build) sowie libaacs/libbdplus, eine externe KEYDB und optionale Backends hinzu; DVD-Strukturschutz (ARccOS/PuppetLock) wird toleriert. Wir erstellen damit legale Privatkopien eigener Discs – wie DVDFab. Schlägt die Entschlüsselung fehl, erscheint eine verständliche Meldung (siehe `docs/bluray.md`).

## Befehle

```bash
npm install                                  # Frontend-Abhängigkeiten
cargo test --workspace                       # alle Rust-Tests (Core + Tauri-App)
cargo test --test naming                     # eine Integrationstest-Datei
npm test                                     # alle UI-Tests
npx vitest run tests/ui/Queue.test.ts        # eine UI-Testdatei
cargo clippy --workspace --all-targets -- -D warnings  # Rust-Lint
cargo fmt --check                            # Rust-Format prüfen
npm run format:check                         # Frontend-Format prüfen
npm run format                               # Frontend formatieren
npm run lint                                 # ESLint
npm run check                                # svelte-check (Typen)
npm run tauri dev                            # App im Dev-Modus starten
npm run tauri build                          # Installer (NSIS) bauen
powershell -ExecutionPolicy Bypass -File scripts/verify-bundle.ps1  # Installer prüfen
powershell -ExecutionPolicy Bypass -File scripts/fetch-ffmpeg.ps1  # FFmpeg-Sidecar holen (einmalig)
powershell -ExecutionPolicy Bypass -File scripts/fetch-bluray.ps1  # libaacs/libbdplus holen (einmalig, sonst bricht der Rust-Build ab)
```

Achtung: Die Projektwurzel ist das Core-Paket – ein nacktes `cargo test` testet nur den Core, deshalb immer `--workspace`. Integrationstests mit echtem FFmpeg brauchen den Sidecar in `src-tauri/binaries/`.

## Roadmap

Arbeit an Roadmap-Tasks richtet sich nach [Roadmap/AGENTS.md](Roadmap/AGENTS.md); aktuelle Task-Dateien liegen in `Roadmap/Tasks/`, der Projektstand in `Roadmap/README.md`.

## Dokumentation (bei Bedarf laden)

Lies nur die Dateien, die für deine aktuelle Aufgabe relevant sind:

- [docs/bluray.md](docs/bluray.md) – Lies das vor Blu-ray-, UHD- oder Entschlüsselungsarbeit. Schutzsysteme, offene Wege, Grenzen.
- [docs/architecture.md](docs/architecture.md) – Lies das vor Strukturänderungen, neuen Komponenten oder Abhängigkeiten. Tech-Stack, Schichten, Traits.
- [docs/testing.md](docs/testing.md) – Lies das, bevor du Tests schreibst oder die Test-Konfiguration änderst. Befehle, Ablageorte, Fertig-Kriterien.
- [docs/code-style.md](docs/code-style.md) – Lies das vor dem Schreiben oder Formatieren von Code.
- [docs/conventions.md](docs/conventions.md) – Lies das bei Benennung, Dateiorganisation, Fehlerbehandlung oder Commits.
- [docs/design.md](docs/design.md) – Lies das, bevor du an der Oberfläche (Svelte, CSS) arbeitest. Design-Entwurf und Tokens.
- [docs/project-brief.md](docs/project-brief.md) – Lies das, wenn Ziel, Umfang oder Nicht-Ziele unklar sind.

## Grenzen

- Keine neuen Abhängigkeiten ohne kurze Begründung im Commit bzw. in der Task-Datei; keine kostenpflichtigen Dienste.
- Keine API-Schlüssel, FFmpeg-Binaries oder generierten Testvideos committen.
- Archivdateien nie ohne Nachfrage überschreiben oder löschen.
