# Plattenbau – Roadmap

Projektübergreifendes Gedächtnis. Agenten lesen diese Datei vor jedem Task und aktualisieren sie, wenn sich etwas ergibt, das über einen einzelnen Task hinausgeht. Regeln für die Arbeit: [AGENTS.md](AGENTS.md).

## Projektziel

Plattenbau ist ein Windows-Desktopprogramm (Rust + Tauri), mit dem eine private DVD-Sammlung (Serien wie Doctor Who sowie Filme) sauber benannt, mit Metadaten und Artwork versehen und Jellyfin/Kodi-kompatibel auf einer externen Festplatte archiviert wird. Das Programm soll performant sein und viele Discs hintereinander über eine Warteschlange abarbeiten können.

**Was die Software tut:** Der Nutzer wählt eine Quelle (lesbares DVD-Laufwerk oder ein Ordner mit `VIDEO_TS`-Struktur, ISO oder MKV-Dateien) und einen Zielordner. Plattenbau analysiert die Titel (Laufzeit, Kapitel, Ton- und Untertitelspuren), sucht die Serie bzw. den Film in kostenlosen Online-Datenbanken (TMDB als Hauptquelle, TVmaze als Fallback, Fanart.tv optional für Artwork), schlägt eine Zuordnung DVD-Titel → Episode vor, die der Nutzer bestätigt oder korrigiert, und exportiert dann – wahlweise verlustfrei als MKV (Remux) oder komprimiert als H.265/H.264 in MKV/MP4 mit Qualitätsstufen und Hardware-Beschleunigung. Dateien werden nach Jellyfin-Schema benannt (`Doctor Who (2005)/Season 01/Doctor Who (2005) - S01E01 - Rose.mkv`), dazu kommen `.nfo`-Dateien, Poster, Fanart und Vorschaubilder. Eine GUI zeigt Auswahl, Zuordnung, Warteschlange und Fortschritt.

**Zielgruppe:** Ein einzelner Privatnutzer unter Windows ohne Fachkenntnisse zu Video-Codecs, der seine eigene DVD-Sammlung digitalisieren möchte. Die Oberfläche muss deshalb verständliche Standardwerte und klare Meldungen bieten.

**Nicht-Ziele:**
- Umgehung von Kopierschutz (CSS o. ä.) – wird weder eingebaut noch integriert (§ 95a UrhG). Geschützte Discs werden erkannt und mit klarer Meldung übersprungen.
- Blu-ray, ISO-Abbilder als *Ausgabe*, Untertitel-OCR (DVD-Bilduntertitel bleiben Bilduntertitel).
- Kostenpflichtige Metadatenquellen (z. B. TheTVDB mit Abo) – die Provider-Architektur soll sie aber später ermöglichen.
- macOS/Linux, eigener Mediaplayer, Mediaserver-Funktionen.

## Aktueller Status

Stand: 2026-11-27 – Roadmap angelegt, noch kein Task begonnen.

| Task | Titel | Status |
|---|---|---|
| 01 | Projektgerüst & FFmpeg-Anbindung | offen |
| 02 | Quelle analysieren | offen |
| 03 | Durchstich: verlustfreier MKV-Export | offen |
| 04 | Laufwerke & Disc-Erkennung | offen |
| 05 | Metadaten: TMDB | offen |
| 06 | Metadaten: TVmaze & Fanart.tv | offen |
| 07 | Suchdialog in der GUI | offen |
| 08 | Episodenzuordnung | offen |
| 09 | Benennung & Ordnerstruktur | offen |
| 10 | NFO & Artwork | offen |
| 11 | Spurenauswahl | offen |
| 12 | Komprimierte Profile | offen |
| 13 | Warteschlange | offen |
| 14 | Archiv-Sicherheit | offen |
| 15 | Einstellungen & Abschluss-Komfort | offen |
| 16 | Windows-Installer | offen |

Status ist `offen`, `läuft` (Datei trägt das Präfix `RUN_`) oder `erledigt` (Datei liegt in `Archiv/`). Die Tabelle wird beim Archivieren eines Tasks aktualisiert.

## Taskübergreifende Entwicklungsinfos

Globale Informationen, Architekturentscheidungen und Wissen, das für das gesamte Projekt gilt. Wird laufend ergänzt; jeden Eintrag mit dem Task kennzeichnen, aus dem er stammt.

**Im Interview festgelegt (vor Task_01):**
- **Plattform:** nur Windows (10/11, x64).
- **Stack:** Rust-Kern + Tauri (v2) als Desktop-Hülle; Frontend Svelte + TypeScript (Annahme, in Task_01 bestätigen).
- **Video-Werkzeug:** FFmpeg/ffprobe werden als externe Prozesse angesteuert und mitgeliefert (Tauri-Sidecar). Bevorzugt FFmpeg ≥ 7.1 mit `dvdvideo`-Demuxer (libdvdnav/libdvdread) zum Lesen von DVD-Strukturen; ohne libdvdcss.
- **Metadaten:** TMDB (Hauptquelle, kostenloser API-Schlüssel), TVmaze (kostenlos, ohne Schlüssel, Fallback/Abgleich, nur Englisch), Fanart.tv (optional, kostenloser Personal-Key). Datenquellen hinter einer austauschbaren Schnittstelle (Provider-Trait).
- **Sprache der Metadaten:** Deutsch, Fallback Englisch; in den Einstellungen änderbar.
- **Spuren:** Sprachfilter, Standard Deutsch + Englisch für Ton und Untertitel; vor dem Start änderbar.
- **Ausgabe:** MKV verlustfrei (Remux), H.265/HEVC, H.264 (MKV oder MP4); Qualitätsstufen; Hardware-Encoder automatisch erkennen (NVENC/AMF/QSV), Fallback CPU (x264/x265).
- **Archivstruktur:** Jellyfin/Kodi-Konvention mit `.nfo` + `poster.jpg`/`fanart.jpg`; Episodenschema `SxxEyy`.
- **Zuordnung:** Automatischer Vorschlag + Bestätigung durch den Nutzer.
- **Ablauf:** Warteschlange – nächste Disc einlesen, während die vorherige kodiert wird.
- **Testing:** cargo test (`tests/*.rs`) + Vitest (`tests/ui/`); Befehle in `docs/testing.md`, Task_01 ergänzt fehlende.

## Auffälligkeiten & Details

Dinge, die global noch zu beachten sind: Besonderheiten, bekannte Einschränkungen, kleinere Details. Wird laufend ergänzt.

- **Kopierschutz:** Kommerzielle DVDs (auch Doctor Who) sind meist CSS-geschützt. Plattenbau entschlüsselt nicht; es verarbeitet nur, was lesbar ist, und meldet geschützte Discs verständlich. Keine Bibliotheken oder Anleitungen zur Umgehung einbinden oder verlinken.
- **DVD-Reihenfolge ≠ Ausstrahlungsreihenfolge:** Episoden können auf Discs anders sortiert, mehrfach in einem Titel oder über Discs verteilt sein. Doctor Who ist der Härtetest: klassische Serie (1963) und neue Serie (2005) sind getrennte Einträge, viele mehrteilige Geschichten.
- **Gute Testfälle:** Doctor Who (2005), Doctor Who (1963), mindestens ein Film.
- **MP4 + DVD-Untertitel:** MP4 kann keine VobSub-Bilduntertitel aufnehmen – bei MP4-Ausgabe muss die GUI das klar anzeigen.
- **PAL/Interlacing:** DVDs sind meist interlaced (576i/25); bei komprimierter Ausgabe muss deinterlaced werden, beim Remux nicht.
- **Projekt-Setup** (Git, `.gitignore`, `docs/`, Root-`AGENTS.md`, Werkzeugkonfiguration) wurde nach der Roadmap mit `project-init` erledigt. Projektweite Regeln stehen in der Root-`AGENTS.md` und in `docs/`; das Oberflächen-Design in `docs/design.md`.
