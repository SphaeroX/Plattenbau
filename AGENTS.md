# Plattenbau

Windows-Desktopprogramm zum Archivieren einer privaten DVD-Sammlung: Titel analysieren, Metadaten aus TMDB/TVmaze/Fanart.tv holen, Episoden zuordnen, Jellyfin-gerecht benennen und per FFmpeg als MKV/H.265/H.264 auf eine externe Festplatte schreiben. Stack: Rust (Core-Library) + Tauri v2 + Svelte/TypeScript.

## Oberste Regeln

1. **Test-Driven Development ist Pflicht.** Immer zuerst einen fehlschlagenden Test schreiben (Rust: `cargo test`, Frontend: Vitest), dann den minimalen Code, dann refaktorieren (Red, Green, Refactor). Kein Produktivcode ohne vorher fehlschlagenden Test. Bugfixes beginnen mit einem Test, der den Fehler reproduziert.
   - Bestehende Tests nie ändern, löschen oder abschwächen, um Grün zu erreichen. Schlägt ein Test fehl, wird die Implementierung korrigiert. Ist der Test selbst falsch: begründen und Freigabe einholen.
   - Reparaturbudget: höchstens 3 Versuche pro fehlschlagendem Test, danach anhalten und berichten (welche Tests, was versucht, Vermutung zur Ursache).
   - Zuerst die Tests ausführen, die zur Änderung gehören (Zuordnung in `docs/testing.md`); die komplette Suite bei gemeinsam genutztem Code und vor Abschluss eines Roadmap-Tasks.
   - Tests setzen nie Internet, ein echtes DVD-Laufwerk, eine bestimmte GPU oder echte API-Schlüssel voraus.
2. **Dokumentation aktuell halten.** Ändert sich Tech-Stack, Architektur, Konventionen, Code-Style, Design oder Testing, aktualisiere sofort im selben Arbeitsschritt die passende Datei in `docs/`. Eine Aufgabe ist erst erledigt, wenn `docs/` stimmt.
3. **Umgebung:** Rust nur über rustup gemäß `rust-toolchain.toml`; JavaScript-Pakete nur mit `npm` (kein yarn/pnpm). FFmpeg nie global voraussetzen, sondern über den konfigurierten Sidecar-Pfad.
4. **Kein Kopierschutz-Umgehen.** Keine Entschlüsselung, keine Einbindung oder Verlinkung von libdvdcss o. ä. Geschützte Discs werden erkannt und gemeldet (rechtlicher Grund: § 95a UrhG).

## Befehle

```bash
npm install                                  # Frontend-Abhängigkeiten
cargo test                                   # alle Rust-Tests (ab Task_01)
cargo test --test naming                     # eine Integrationstest-Datei
npm test                                     # alle UI-Tests
npx vitest run tests/ui/Queue.test.ts        # eine UI-Testdatei
cargo clippy --all-targets -- -D warnings    # Rust-Lint
cargo fmt --check                            # Rust-Format prüfen
npm run format:check                         # Frontend-Format prüfen
npm run format                               # Frontend formatieren
```

Ab Task_01 kommen `npm run lint`, `npm run check` und `npm run tauri dev` hinzu; Task_01 trägt sie hier und in `docs/testing.md` nach.

## Roadmap

Arbeit an Roadmap-Tasks richtet sich nach [Roadmap/AGENTS.md](Roadmap/AGENTS.md); aktuelle Task-Dateien liegen in `Roadmap/Tasks/`, der Projektstand in `Roadmap/README.md`.

## Dokumentation (bei Bedarf laden)

Lies nur die Dateien, die für deine aktuelle Aufgabe relevant sind:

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
