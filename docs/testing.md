# Testing-Strategie

> Wann lesen: bevor du Tests schreibst oder die Test-Konfiguration änderst.

## Testing-Suite

- **Rust: `cargo test`** – eingebauter Standard, schneller Zyklus, keine Zusatzabhängigkeit. HTTP-Mocks mit `wiremock` oder `httpmock`.
- **Frontend: Vitest** – nativer Partner von Vite, passt zu Svelte/TypeScript. Komponenten-Tests mit `@testing-library/svelte` + `jsdom` (wird mit dem Scaffolding in Task_01 ergänzt).

## TDD-Ablauf (verbindlich)

1. Red: Test schreiben, ausführen, Fehlschlag prüfen.
2. Green: minimalen Code schreiben, bis der Test besteht.
3. Refactor: aufräumen, Tests bleiben grün.

## Befehle

```bash
cargo test                         # alle Rust-Tests (ab Task_01 verfügbar)
cargo test --test naming           # eine Integrationstest-Datei, hier tests/naming.rs
cargo test season_path             # Tests nach Namensfilter
cargo test -p plattenbau-core      # nur Core-Library
npm test                           # alle UI-Tests (vitest run)
npx vitest run tests/ui/Queue.test.ts   # eine UI-Testdatei
npx vitest run -t "zeigt Fortschritt"   # einzelner UI-Test nach Name
npm run test:watch                 # Watch-Modus
```

Solange keine Tests existieren, meldet `npm test` „No test files found“ (Exit 1) – das ist erwartet.

## Welche Tests wann ausführen

- Änderungen im Core → `cargo test -p plattenbau-core` und die betroffene Datei unter `tests/`.
- Änderungen in `src-tauri/` → `cargo test` komplett.
- Änderungen in `src/` (Svelte) → betroffene Datei unter `tests/ui/`.
- Änderungen an gemeinsam genutzten Typen/Commands (Core ↔ Frontend) → beide Suiten komplett.

## Fertig-Kriterien

Eine Aufgabe ist fertig, wenn mechanisch prüfbar gilt:

1. Betroffene Tests grün; vor Abschluss eines Roadmap-Tasks `cargo test` und `npm test` komplett grün.
2. `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` und `npm run format:check` (ab Task_01 zusätzlich `npm run lint`, `npm run check`) ohne Fehler.
3. Kein bestehender Test wurde geändert, gelöscht oder abgeschwächt (außer ausdrücklich beauftragt).

## Harte Regeln

- Bei fehlschlagendem Test wird die Implementierung korrigiert, nicht der Test.
- Höchstens 3 Reparaturversuche pro fehlschlagendem Test; danach anhalten und berichten.
- Muss ein bestehender Test geändert werden: Grund nennen und Freigabe abwarten.
- Tests setzen **nie** Internet, ein echtes DVD-Laufwerk, eine bestimmte GPU oder echte API-Schlüssel voraus.

## Teststruktur

- Unit-Tests: im Rust-Modul (`#[cfg(test)] mod tests`) für private Logik.
- Integrationstests (Rust): `tests/<bereich>.rs` im Hauptverzeichnis, z. B. `tests/naming.rs`, `tests/episode_matching.rs`.
- UI-Tests: `tests/ui/<Komponente>.test.ts` (per `include` in `vitest.config.ts`).
- Testdaten: kleine handgeschriebene Fixtures (ffprobe-JSON, API-Antworten) in `tests/fixtures/`; synthetische Videos/DVD-Strukturen werden per FFmpeg nach `tests/fixtures/generated/` erzeugt (ignoriert).
- Nur manuell Prüfbares (echte Disc, GPU-Encoder, Optik) wird als Prüfprotokoll in der Task-Datei notiert – zusätzlich, nie anstelle automatischer Tests.

---

Pflege: Bei Änderungen an Testing-Suite oder -Strategie diese Datei sofort aktualisieren.
