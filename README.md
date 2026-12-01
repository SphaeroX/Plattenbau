# Plattenbau

Windows-Programm zum Archivieren einer privaten DVD-Sammlung: Titel einlesen, Serie oder Film online erkennen (TMDB, TVmaze, Wikidata, Fanart.tv), Episoden zuordnen und Jellyfin/Kodi-gerecht auf eine externe Festplatte schreiben – verlustfrei als MKV oder platzsparend als H.265/H.264, mit `.nfo`-Dateien, Postern und Prüfsummen.

> CSS-geschützte Discs werden mit libdvdcss entschlüsselt und archiviert. Nur wenn die Entschlüsselung scheitert, erscheint eine verständliche Meldung.

## Download

Den aktuellen Installer gibt es unter [Releases](https://github.com/SphaeroX/Plattenbau/releases/latest). Er wird von GitHub Actions gebaut (`.github/workflows/release.yml`), sobald ein Versions-Tag `v*` gepusht wird; jeder Push auf `main` läuft durch die Tests (`.github/workflows/ci.yml`).

## Installation

1. `Plattenbau_<version>_x64-setup.exe` ausführen (Installation nur für den aktuellen Benutzer, keine Administratorrechte nötig).
2. Windows SmartScreen kann warnen („Unbekannter Herausgeber“), weil der Installer nicht kostenpflichtig signiert ist: **Weitere Informationen → Trotzdem ausführen**.
3. Plattenbau starten → **Einstellungen**: Archivordner auf der externen Festplatte wählen und optional einen kostenlosen TMDB-API-Schlüssel eintragen (ohne Schlüssel sucht Plattenbau über TVmaze; Serien- und Episodentitel kommen dann über Wikidata in der eingestellten Sprache, Beschreibungen bleiben Englisch).

Beim Deinstallieren bleiben Archiv, Einstellungen und Warteschlange erhalten.

## Ablauf

1. **Neue Disc** – Laufwerk oder Ordner (`VIDEO_TS`, ISO, MKV) wählen; Titel werden analysiert, Kurz-, Doppel- und „Play-All“-Titel abgewählt.
2. **Zuordnung** – Serie/Film suchen (vorbefüllt aus dem Disc-Namen), Staffel/Disc wählen, Vorschlag Titel → Episode prüfen.
3. **Ausgabe** – Format (Verlustfrei · H.265 · H.264/MP4), Qualität, Ton- und Untertitelspuren → **In Warteschlange**.
4. **Warteschlange** – läuft im Hintergrund weiter; während kodiert wird, kann die nächste Disc eingelesen werden.

## Wenn etwas scheitert oder hängt

Plattenbau schreibt mit, was es tut und was FFmpeg meldet: `%LOCALAPPDATA%\de.plattenbau.app\logs\plattenbau.log` (Vorgänger `plattenbau.log.1`). Der Pfad steht unten auf der Seite **Warteschlange**, dort öffnet **Protokollordner öffnen** den Ordner; „Bericht speichern“ nennt ihn ebenfalls. In der Datei stehen jeder FFmpeg-Aufruf mit vollständiger Befehlszeile, seine Fehlermeldungen, einmal pro Minute der Fortschritt und das Ergebnis. API-Schlüssel stehen nie darin.

Meldet FFmpeg 15 Minuten lang keinen Fortschritt (verkratzte Disc, Laufwerk reagiert nicht, Kopierschutz), beendet Plattenbau den Job mit einer Fehlermeldung, statt die Warteschlange zu blockieren. „Erneut“ macht beim unterbrochenen Titel weiter; bereits fertige Titel bleiben erhalten.

## Entwicklung

Voraussetzungen: Rust (rustup, `rust-toolchain.toml`), Node ≥ 26, MSVC Build Tools, WebView2.

```powershell
npm install
powershell -ExecutionPolicy Bypass -File scripts/fetch-ffmpeg.ps1   # FFmpeg-Sidecar + libdvdcss (einmalig)
node scripts/third-party-licenses.mjs                                 # Lizenzliste (einmalig, sonst bricht der Rust-Build ab)
npm run tauri dev                                                     # App im Dev-Modus
cargo test --workspace; npm test                                      # alle Tests
npm run tauri build                                                   # Installer
powershell -ExecutionPolicy Bypass -File scripts/verify-bundle.ps1    # Installer prüfen
```

Der Installer liegt danach unter `target\release\bundle\nsis\`. Regeln für Mitwirkende und KI-Agenten: [AGENTS.md](AGENTS.md), Dokumentation in [docs/](docs/), Roadmap in [Roadmap/](Roadmap/README.md).

## Lizenzen

Plattenbau: MIT ([LICENSE](LICENSE)). Mitgelieferte FFmpeg-Build (gyan.dev): GPL v3; libdvdcss: GPL v2 oder später. Eine Liste aller Drittanbieter-Lizenzen wird beim Build erzeugt und liegt im Installationsordner unter `licenses\`. This product uses the TMDB API but is not endorsed or certified by TMDB.
