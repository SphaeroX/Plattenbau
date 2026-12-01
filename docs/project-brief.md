# Projektbild

> Wann lesen: wenn Ziel, Umfang oder Abgrenzung des Projekts unklar sind.

## Ziel und Zielgruppe

Plattenbau archiviert eine private DVD-Sammlung (Serien wie Doctor Who sowie Filme) sauber benannt, mit Metadaten und Artwork, Jellyfin/Kodi-kompatibel auf einer externen Festplatte. Nutzer ist eine einzelne Privatperson unter Windows ohne Fachwissen zu Video-Codecs – daher verständliche Standardwerte und klare Meldungen.

## Kernfunktionen

- Quellen: lesbares DVD-Laufwerk oder Ordner mit `VIDEO_TS`, ISO oder MKV.
- Titelanalyse: Laufzeit, Kapitel, Ton- und Untertitelspuren; unwichtige Titel markieren.
- Metadaten kostenlos aus TMDB (Deutsch, Fallback Englisch), TVmaze und Fanart.tv; ohne TMDB-Schlüssel kommen deutsche (bzw. eingestellte) Titel von Wikidata.
- Episodenzuordnung als Vorschlag, vom Nutzer bestätigt oder korrigiert; Mehrfachfolgen und Extras.
- Benennung nach Jellyfin-Schema (`Serie (Jahr) - S01E01 - Titel`), `.nfo`-Dateien, Poster, Fanart, Thumbs.
- Ausgabe: MKV verlustfrei, H.265/H.264 in MKV/MP4 mit Qualitätsstufen, Hardware-Encoder mit CPU-Fallback.
- Sprachfilter für Spuren (Standard Deutsch + Englisch).
- Warteschlange mit Fortschritt, Pause und Fortsetzen; Archiv-Sicherheit (Speicherplatz, Temp-Datei, Prüfsummen).
- Kleine, ansprechende GUI mit Quelle/Ziel-Auswahl und Statusanzeige.

## Nicht-Ziele

- CSS-Kopierschutz: wird mit libdvdcss entschlüsselt (§ 95a UrhG), kein Blu-ray.
- Blu-ray, ISO als Ausgabe, Untertitel-OCR.
- Kostenpflichtige Metadatenquellen (z. B. TheTVDB-Abo).
- macOS/Linux, eigener Mediaplayer.

## Rahmenbedingungen

- Plattform: Windows 10/11 x64, ein Nutzer, rein lokal, kein Server.
- Lizenz: MIT. Die mitgelieferte FFmpeg-Build und libdvdcss haben eigene Lizenzen (GPL); Hinweise müssen beiliegen.
- Externe Voraussetzungen: kostenloser TMDB-API-Schlüssel, optional Fanart.tv-Key.
- Umsetzung erfolgt über die Roadmap in `Roadmap/` (siehe `Roadmap/README.md`).

---

Pflege: Bei Änderungen an Zielen oder Umfang diese Datei aktualisieren.
