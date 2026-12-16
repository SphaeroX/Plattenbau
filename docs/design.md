# Design der Oberfläche

> Wann lesen: bevor du an der Oberfläche (Svelte-Komponenten, CSS, Texte in der GUI) arbeitest.

## Quelle

- Entwurf (Claude Design, privat): https://claude.ai/artifact/FqnWDmHna2BPYHhcGamXQU
- Lokale Kopie der Entwurfsdateien: `docs/design/*.dc.html` – reine Referenz für Layout, Texte und Tokens, **kein** Produktivcode. Bei Abweichungen gilt diese Datei.

## Screens (Ablauf)

1. **Neue Disc** (`Main.dc.html`): Quelle (Laufwerk/Ordner, Lesbarkeits-Chip), Ziel-Ordner, Tabelle „Gefundene Titel“ mit Checkboxen; Kurz-/Play-All-/Doppeltitel sind abgewählt und gedimmt. Über der Tabelle eine kompakte Filterleiste: „Alle“ / „Keine“ (wirken nur auf sichtbare Titel), Laufzeit „Mindestens/Höchstens (min)“, Umschaltchips (`aria-pressed`, aktiv in `--ac-soft`/`--ac-ink`) „Doppelte ausblenden“, „Kurze ausblenden“, „Play-All ausblenden“ und – nur bei aktivem Filter – „Filter zurücksetzen“. Kopfzeile ergänzt „· n ausgeblendet“; sind ausgewählte Titel ausgeblendet, steht darunter „n ausgewählte Titel ausgeblendet – wird trotzdem exportiert.“ (`role=status`). Fußleiste: links zweitrangig (`.secondary`) „Rohmaterial exportieren (n)“ mit Unterzeile „Verlustfrei exportieren, ohne Umwandlung, nach Titelnummer benannt“ (braucht Zielordner), rechts der gelbe Hauptknopf „Weiter: Serie oder Film erkennen“ (braucht nur die Analyse). Nicht lesbare Titel/Dateien stehen an ihrer Position in der Liste, ausgegraut (Zeilenhintergrund `--s2`, Text `--mu`), Checkbox gesperrt, Chip „Nicht lesbar“ (`--err-soft`/`--err`) plus Begründung im Klartext.
2. **Zuordnung** (`Zuordnung.dc.html`): Suchfeld (vorbefüllt aus Disc-Name), Typ/Staffel/Disc, Trefferkarten mit Poster; Tabelle DVD-Titel → Episode (Dropdown), Konfidenz-Markierung (Kreis = sicher, Quadrat = prüfen), Laufzeitabweichung, Dateinamen-Vorschau. Unter dem Dropdown jeder Episode: Episodennummer und Episodentitel zum Eintippen (Platzhalter = Titel aus den Metadaten), bei Extras ein Namensfeld. Nicht lesbare Titel erscheinen ausgegraut mit hohlem Kreis, „Nicht lesbar“ und Begründung, ohne Dropdown. Unter der Suche die Erkennung „Erkannt: Film – Begründung“ (nur bei sicherer Erkennung, dann ist der Typ vorgewählt); Treffer der erkannten Art stehen zuerst. Wählt der Nutzer einen Treffer der anderen Art, erscheint statt der Übernahme ein Hinweis mit Begründung und zwei Knöpfen „Trotzdem als Serie übernehmen“ / „Als Film behandeln“ (bzw. umgekehrt). Aufklappbereich „Nicht gefunden? Serie oder Film von Hand benennen“ (Art, Titel, Jahr) unter den Suchtreffern.
3. **Ausgabe** (`Ausgabe.dc.html`): drei Formatkarten (Verlustfrei MKV / H.265 MKV „Empfohlen“ / H.264 MP4), Qualitätsstufe Hoch/Mittel/Klein, Encoder/Deinterlacing-Infos, Spurenauswahl nach Sprachfilter, Fußleiste mit Größenschätzung und Platzprüfung.
4. **Warteschlange** (`Warteschlange.dc.html`): Gesamtfortschritt, Job-Karten mit Status-Chip (Kodieren, Einlesen, Fertig), Episodenliste mit Einzel-Fortschritt, Pausieren, „Nächste Disc“. Neueste Aufträge stehen oben (nur Anzeige, abgearbeitet wird weiter in Eingangsreihenfolge; die Pfeile verschieben sichtbar in ihre Richtung). Fertige Aufträge sind auf eine Kopfzeile eingeklappt (Titel, „Fertig“, Format · Dateianzahl, Knopf „Details“/„Einklappen“ mit `aria-expanded`; das Protokoll bleibt als Aufklapper). In der Gesamtkarte erscheint bei fertigen Aufträgen „Aufräumen (n fertig)“; es entfernt nur Listeneinträge und Arbeitsreste, nie Archivdateien. Fehlerhafte und abgebrochene Aufträge bleiben für „Erneut“. Fertige Backup- und Blu-ray-Ordner-Aufträge zeigen auch eingeklappt unter der Kopfzeile den Knopf „Als ISO sichern“ mit dem Hinweis „ISO ist nichts für Jellyfin – nur zum Aufheben/Mounten.“ und dem ISO-Fortschritt. Links neben „+ Nächste Disc“ steht das Kästchen „Nach Abschluss herunterfahren“ (`ShutdownToggle.svelte`): gilt einmal, ist nach jedem Programmstart aus und wird nach dem Auslösen wieder leer. Ist die Warteschlange fertig, erscheint ein Hinweis mit Countdown (60 s) und dem Knopf „Herunterfahren abbrechen“; Windows zeigt zusätzlich seine eigene Warnung. Die Restzeit gilt für alle verbleibenden Titel: je Job für die laufende Phase (Einlesen bzw. Kodieren), in der Gesamtkarte für die ganze Warteschlange. Das Tempo des laufenden Titels (FFmpeg-Schätzung je Filmsekunde) wird auf die Titellängen der übrigen Titel hochgerechnet; Einlesen und Kodieren laufen parallel, es zählt der längere Strang. Eine Phase, die noch nirgends läuft (z. B. Kodieren während nur eingelesen wird), hat kein Tempo und fehlt in der Schätzung.

Gemeinsam: linke Seitenleiste (Logo, Navigation – unter „Warteschlange“ erscheint, solange ein Auftrag einliest oder kodiert, ein kompakter Block: Phase · Auftrag (bei mehreren „n Aufträge in Arbeit“), „42 % · +n wartend“ und ein 4-px-Balken in `--ac` mit `role=progressbar`; Klick öffnet die Warteschlange, im Leerlauf kein Block – Ziel-Laufwerk mit Füllstand, Hell/Dunkel-Umschalter, Quellen-Attribution); Schrittanzeige 1–3 oben rechts.

## Blu-ray-Zustände (Task_26)

Blu-ray nutzt dieselben Screens, ergänzt aber einen sichtbaren Fähigkeitskopf statt einer Modal-Flut:

- Statuskarte in den Einstellungen unter der FFmpeg-Karte: Stufen-Chip („keine“, „nur Metadaten“, „AACS“, „AACS+BD+“, „vollständig“), KEYDB-Pfad/-Alter/„Aktualisieren“, BD+-Zustand, fehlende DLLs mit Beschaffungshinweis.
- Im Analyse-Kopf: Disc-Art, MKB, Disc-ID, BD+- und Verschleierungszustand; Warnungen als `role="alert"`, drei Ebenen (Info, Warnung, Blockade).
- Titeltabelle: Playlistnummer, Segmentzahl, Verdikt „bestätigt“/„verdächtig“/„Alternative“, Aktion „Als richtige Playlist merken“; `bdplusRisk` mit Warnsymbol und Tooltip.
- Export wird nur gesperrt, wenn er sicher scheitert (Stufe `None` oder alle Titel ohne Schlüssel) – nicht bei bloßen Warnungen.
- Einstellungen: Karte „Blu-ray“ mit KEYDB-Pfad, Quell-URL, Auto-Update und Schalter „BD+ ohne VM/Tabellen zulassen“; Statuskarte darunter, darunter die FFmpeg-Karte.
- „Merken“ an einer Zeile wechselt die Beschriftung auf „Gemerkt“ und lässt die übrige Tabelle unverändert; Fehler stehen als `alert` unter der Tabelle.
- Neue Zustände nutzen ausschließlich vorhandene Tokens (`--err-soft`, `--warn-soft`, `--info-soft`, `--ok-soft`).

## UHD- und Hintergrund-Zustände (Task_30/31)

- Statuskarte: UHD-Stufe `uhd`, Zeile „Hintergrund“ mit erkannten Entschlüsselern
  („kein Entschlüsseler aktiv“ sonst), Chip `disc.inf` an der letzten Disc.
- Analyse-Kopf: UHD-Chip plus HDR-Format (Dolby Vision, HDR10+, HDR), bei
  fremder `disc.inf` ein Chip mit Tooltip; bei aktivem Entschlüsseler ein
  `role="status"`-Hinweis mit Knopf „Transparent lesen“, der die Analyse erneut
  startet.
- Titeltabelle: `MKV`/Quelle bleiben; transparent gelesene Titel tragen den Chip
  „Transparent“ mit Tooltip auf die fehlenden Kapitel und verhalten sich sonst
  wie normale Titel, die fehlenden Kapitel stehen als Warnung im Kopf.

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

## Rettungsmodus in der Warteschlange (Task_32–34)

- Job mit Lesefehler: neben „Erneut“ die Geisterknöpfe „Mit Lücken retten“ (schnell, Sekunden-Lücken) und „Sektorgenau retten“ (langsam, höchstens 30 min pro Titel, nur unlesbare Sektoren fehlen; Tooltip erklärt beides). „Sektorgenau retten“ bleibt auch nach einem gescheiterten Lückenlauf sichtbar.
- Status-Chip neben dem Job-Status: „Rettungsmodus“ bzw. „Sektorgenau“ (Token `--ac-soft`). Was fehlt, steht als Hinweis am Job („Titel 2 (sektorgenau): 12 von 3104 Sektoren unlesbar …“).
