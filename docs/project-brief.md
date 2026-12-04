# Projektbild

> Wann lesen: wenn Ziel, Umfang oder Abgrenzung des Projekts unklar sind.

## Ziel und Zielgruppe

Plattenbau archiviert eine private DVD- **und Blu-ray-Sammlung** (Serien wie Doctor Who sowie Filme) sauber benannt, mit Metadaten und Artwork, Jellyfin/Kodi-kompatibel auf einer externen Festplatte. Nutzer ist eine einzelne Privatperson unter Windows ohne Fachwissen zu Video-Codecs – daher verständliche Standardwerte und klare Meldungen.

## Kernfunktionen

- Quellen: lesbares DVD-/Blu-ray-Laufwerk oder Ordner mit `VIDEO_TS`/`BDMV`, ISO oder MKV.
- Kopierschutz: CSS (libdvdcss) und Blu-ray AACS/BD+ (libaacs/libbdplus, KEYDB, optionale MakeMKV-/Hintergrund-Entschlüsseler-Unterstützung); DVD-Strukturschutz (ARccOS/PuppetLock/RipGuard) wird mit Fehlertoleranz übersprungen und als Lückenrisiko gemeldet. Verkratzte Discs: Lesefehler werden erkannt, der Rettungsmodus springt über Fehlstellen und meldet die Lücken. Legale Privatkopien eigener Discs, wie mit DVDFab.
- Titelanalyse: Laufzeit, Kapitel, Ton- und Untertitelspuren; unwichtige Titel markieren.
- Metadaten kostenlos aus TMDB (Deutsch, Fallback Englisch), TVmaze und Fanart.tv; ohne TMDB-Schlüssel kommen deutsche (bzw. eingestellte) Titel von Wikidata.
- Episodenzuordnung als Vorschlag, vom Nutzer bestätigt oder korrigiert; Mehrfachfolgen und Extras.
- Benennung nach Jellyfin-Schema (`Serie (Jahr) - S01E01 - Titel`), `.nfo`-Dateien, Poster, Fanart, Thumbs (`.nfo` und Vorschaubild je Episode in den Einstellungen abschaltbar).
- Ausgabe: MKV verlustfrei, H.265/H.264 in MKV/MP4 mit Qualitätsstufen, Hardware-Encoder mit CPU-Fallback.
- Sprachfilter für Spuren (Standard Deutsch + Englisch).
- Warteschlange mit Fortschritt, Pause und Fortsetzen; Archiv-Sicherheit (Speicherplatz, Temp-Datei, Prüfsummen).
- Kleine, ansprechende GUI mit Quelle/Ziel-Auswahl und Statusanzeige.

## Nicht-Ziele

- CSS- und Blu-ray-Kopierschutz: wird entschlüsselt; legale Privatkopien eigener Discs wie bei DVDFab/MakeMKV. Blu-ray über Community-Schlüssel und optionale Fremdsoftware, UHD experimentell; keine Rechtsberatung.
- ISO als _Ausgabe_, Untertitel-OCR, BD-J-Menüs.
- Kostenpflichtige Metadatenquellen (z. B. TheTVDB-Abo).
- macOS/Linux, eigener Mediaplayer.

## Rahmenbedingungen

- Plattform: Windows 10/11 x64, ein Nutzer, rein lokal, kein Server.
- Lizenz: MIT. Die mitgelieferte FFmpeg-Build und libdvdcss haben eigene Lizenzen (GPL); libaacs und libbdplus stehen unter LGPL. Hinweise müssen beiliegen. KEYDB, BD+-VM-Dateien und MakeMKV werden nicht gebündelt.
- Externe Voraussetzungen: kostenloser TMDB-API-Schlüssel, optional Fanart.tv-Key.
- Umsetzung erfolgt über die Roadmap in `Roadmap/` (siehe `Roadmap/README.md`).

---

Pflege: Bei Änderungen an Zielen oder Umfang diese Datei aktualisieren.
