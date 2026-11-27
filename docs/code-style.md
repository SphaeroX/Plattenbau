# Code-Styling und Formatierung

> Wann lesen: vor dem Schreiben, Ändern oder Formatieren von Code.

## Werkzeuge

- Rust-Formatter: rustfmt – `cargo fmt` (Konfiguration `rustfmt.toml`).
- Rust-Linter: clippy – `cargo clippy --workspace --all-targets -- -D warnings`.
- Frontend-Formatter: Prettier mit `prettier-plugin-svelte` – `npm run format` / `npm run format:check` (Konfiguration `.prettierrc.json`).
- Frontend-Linter und Typprüfung: ESLint (`eslint.config.js`) – `npm run lint`; `svelte-check` – `npm run check`.
- Svelte 5 mit Runes (`$props`, `$state`); Komponenten-Styles im `<style>`-Block der Komponente, Farben nur über `var(--…)` aus `src/lib/styles/tokens.css`.
- `.editorconfig` legt Einrückung und Zeilenenden fest; die Regeln dort und in den Tool-Konfigurationen sind maßgeblich.

## Verbindlich

- Kein `unwrap()`/`expect()` in Produktivcode, außer bei nachweislich unmöglichen Fällen mit Kommentar. Fehlertypen im Core mit `thiserror`; `anyhow` höchstens in der Tauri-Schicht.
- TypeScript im `strict`-Modus; kein `any` ohne begründenden Kommentar.
- Nutzersichtbare Texte auf Deutsch; Bezeichner, Kommentare im Code und Log-Meldungen auf Englisch.
- Farben, Abstände und Schriften im Frontend nur über die Design-Tokens aus `docs/design.md`, keine hartkodierten Werte.

## Empfehlung

- Kleine, reine Funktionen für Parser und Befehlsaufbau; Seiteneffekte an den Rand (Traits).

---

Pflege: Bei Änderungen an Stil- oder Tool-Regeln diese Datei sofort aktualisieren.
