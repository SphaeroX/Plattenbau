# Design der Oberfläche

> Wann lesen: bevor du an der Oberfläche (Svelte-Komponenten, CSS, Texte in der GUI) arbeitest.

## Quelle

- Entwurf (Claude Design, privat): https://claude.ai/artifact/FqnWDmHna2BPYHhcGamXQU
- Lokale Kopie der Entwurfsdateien: `docs/design/*.dc.html` – reine Referenz für Layout, Texte und Tokens, **kein** Produktivcode. Bei Abweichungen gilt diese Datei.

## Screens (Ablauf)

1. **Neue Disc** (`Main.dc.html`): Quelle (Laufwerk/Ordner, Lesbarkeits-Chip), Ziel-Ordner, Tabelle „Gefundene Titel“ mit Checkboxen; Kurz-/Play-All-/Doppeltitel sind abgewählt und gedimmt. Nicht lesbare Titel/Dateien stehen an ihrer Position in der Liste, ausgegraut (Zeilenhintergrund `--s2`, Text `--mu`), Checkbox gesperrt, Chip „Nicht lesbar“ (`--err-soft`/`--err`) plus Begründung im Klartext.
2. **Zuordnung** (`Zuordnung.dc.html`): Suchfeld (vorbefüllt aus Disc-Name), Typ/Staffel/Disc, Trefferkarten mit Poster; Tabelle DVD-Titel → Episode (Dropdown), Konfidenz-Markierung (Kreis = sicher, Quadrat = prüfen), Laufzeitabweichung, Dateinamen-Vorschau. Unter dem Dropdown jeder Episode: Episodennummer und Episodentitel zum Eintippen (Platzhalter = Titel aus den Metadaten), bei Extras ein Namensfeld. Nicht lesbare Titel erscheinen ausgegraut mit hohlem Kreis, „Nicht lesbar“ und Begründung, ohne Dropdown. Aufklappbereich „Nicht gefunden? Serie oder Film von Hand benennen“ (Art, Titel, Jahr) unter den Suchtreffern.
3. **Ausgabe** (`Ausgabe.dc.html`): drei Formatkarten (Verlustfrei MKV / H.265 MKV „Empfohlen“ / H.264 MP4), Qualitätsstufe Hoch/Mittel/Klein, Encoder/Deinterlacing-Infos, Spurenauswahl nach Sprachfilter, Fußleiste mit Größenschätzung und Platzprüfung.
4. **Warteschlange** (`Warteschlange.dc.html`): Gesamtfortschritt, Job-Karten mit Status-Chip (Kodieren, Einlesen, Fertig), Episodenliste mit Einzel-Fortschritt, Pausieren, „Nächste Disc“. Unter den Jobs steht eine Karte „Protokolldatei“ (`LogInfo.svelte`: Pfad in Mono-Schrift, kurzer Hinweis, Ghost-Button „Protokollordner öffnen“) – nicht im Entwurf enthalten, im Stil der übrigen Karten.

Gemeinsam: linke Seitenleiste (Logo, Navigation, Ziel-Laufwerk mit Füllstand, Hell/Dunkel-Umschalter, Quellen-Attribution); Schrittanzeige 1–3 oben rechts.

## Verbindlich

- **Theme:** Dunkel ist Standard, Hell per Umschalter; umgesetzt als CSS-Variablen auf dem Wurzelelement (`.pb` / `.pb.light`). Keine hartkodierten Farben in Komponenten.
- **Schriften:** Space Grotesk (Überschriften, 600/700), Inter (Text, 400–600), JetBrains Mono (Dateinamen, Laufzeiten, Pfade, Disc-Labels). Lokal bündeln, nicht zur Laufzeit von Google laden (Offline-Betrieb).
- **Zugänglichkeit:** Klickziele ≥ 44 px; echte `<button>`, `<a>`, `<input>` mit `<label>`; Textkontrast ≥ 4.5:1; Status nie nur über Farbe (Form/Text zusätzlich).
- **Sprache:** alle sichtbaren Texte Deutsch; Episodentitel aus den Metadaten wie geliefert.
- **Keine Emojis**, Icons als Inline-SVG mit Strich (1.8 px).

## Tokens

| Token      | Dunkel    | Hell      | Verwendung                             |
| ---------- | --------- | --------- | -------------------------------------- |
| `--bg`     | `#121417` | `#F2F1EE` | Fensterhintergrund                     |
| `--s1`     | `#1A1D22` | `#FFFFFF` | Karten, Seitenleiste                   |
| `--s2`     | `#23272E` | `#EAE9E5` | Eingabefelder, Chips, Leisten          |
| `--line`   | `#30353D` | `#D6D4CE` | Rahmen, Trennlinien                    |
| `--tx`     | `#E9EBEE` | `#17191C` | Text                                   |
| `--mu`     | `#A3AAB5` | `#555B64` | Sekundärtext                           |
| `--ac`     | `#F2B544` | `#E6A21A` | Akzent (Buttons, Fortschritt, Auswahl) |
| `--ac-ink` | `#F2B544` | `#835600` | Akzent als Textfarbe                   |
| `--on-ac`  | `#17191C` | `#17191C` | Text auf Akzentfläche                  |
| `--ok`     | `#4CC9A6` | `#17775C` | Erfolg / sicher                        |
| `--err`    | `#F28B82` | `#B23B30` | Fehler / geschützte Disc               |
| `--info`   | `#8AB4F8` | `#2B5FB8` | Hinweise, Einlesen                     |

`*-soft`-Varianten (14 % bzw. 10–16 % Deckkraft) dienen als Chip-Hintergründe. Radien: 8 px (Bedienelemente), 10–12 px (Karten), 999 px (Chips). Abstände: 4er-Raster, Kartenpadding 18 px, Seitenpadding 28/36 px.

## Offene Entscheidungen

- Einstellungsseite, Suchdialog-Fehlerzustände (kein Treffer, kein API-Schlüssel) und Meldung „Disc kopiergeschützt“ sind noch nicht entworfen – bei Task_07/Task_15 bzw. Task_04 ergänzen.

---

Pflege: Bei Änderungen an Layout, Tokens oder Screens diese Datei (und bei Bedarf den Entwurf) sofort aktualisieren.
