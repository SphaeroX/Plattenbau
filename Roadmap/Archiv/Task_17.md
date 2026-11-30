# Task_17 – Kopiergeschützte DVDs (CSS) entschlüsseln

## Ziel

Kommerzielle, CSS-geschützte DVDs sollen sich archivieren lassen. Die App soll die
Entschlüsselung nicht mehr nur „erkennen“, sondern aktiv nutzen und typische
Problemfälle abfangen.

## Hintergrund

Der mitgelieferte FFmpeg-Build (gyan.dev release-full) enthält libdvdcss statisch
(Marker `DVDCSS_METHOD`, Win2K-Gerätezugriff im Binary). Die App nutzt das aber nicht
aus: `analyze_source` bricht beim ersten Titel mit kopierschutz-typischer
Fehlermeldung komplett ab, und es gibt kein Ausweichverfahren bei
Regionskonflikten oder einzelnen unlesbaren Titeln.

## Umsetzung (TDD)

1. `CommandSpec` bekommt Umgebungsvariablen (`env`), damit libdvdcss gesteuert
   werden kann.
2. Neues Core-Modul `dvd`: Erkennung von CSS-Unterstützung (statischer Marker oder
   libdvdcss-DLL neben FFmpeg), Ausweichmethoden (`DVDCSS_METHOD=key`, `title`),
   PATH-Erweiterung für eine mitgelieferte DLL.
3. `source`: Bei kopierschutz-typischem Fehler Titel mit den Ausweichmethoden
   erneut probieren; die erfolgreiche Methode am Titel merken. Ein einzelner
   unlesbarer Titel bricht die Analyse nicht mehr ab – nur wenn **kein** Titel
   lesbar ist, gibt es `CopyProtected`.
4. Export/Staging/Encoding setzen die gemerkte Methode ebenfalls.
5. `ffmpeg::FfmpegStatus` meldet CSS-Fähigkeit; GUI zeigt sie an und warnt, wenn
   der konfigurierte FFmpeg-Build keine Entschlüsselung kann.
6. `scripts/fetch-ffmpeg.ps1` legt zusätzlich eine libdvdcss-DLL (x64, aus dem
   MSYS2-Paket, SHA-256-geprüft) als Resource neben die App; Bundle/Lizenzprüfung und
   README/Lizenzen werden ergänzt. Damit funktioniert auch ein fremder FFmpeg-Build
   ohne statische Einbindung, sobald er die DLL im selben Ordner findet.
7. Doku aktualisieren (Kopierschutz ist jetzt entschlüsselbar).

## Tests

- `tests/dvd_css.rs`: Retry-Reihenfolge, Teil-Ausfall, kompletter Ausfall,
  Methoden-Übergabe an Export/Staging/Encoding, DLL-/Marker-Erkennung.
- `tests/process.rs`: Umgebungsvariablen erreichen den Prozess.
- `tests/drives.rs`: libdvdcss-Fehlertexte und neue Meldung.
- `tests/ffmpeg_status.rs`, `tests/ui/FfmpegStatus.test.ts`: CSS-Status.
- Bestehende Tests werden nur um neue Pflichtfelder ergänzt, nicht abgeschwächt.

## Manuelles Prüfprotokoll (kein Laufwerk im Entwicklungsrechner)

1. `scripts/fetch-ffmpeg.ps1` ausführen; im Ordner `src-tauri/binaries/` liegen
   `libdvdcss-2.dll` und `DVDCSS-LICENSE.txt`.
2. Einstellungen öffnen: „CSS-Entschlüsselung: ja“, keine Warnung.
3. Kommerzielle CSS-Disc einlegen (z. B. Doctor Who), einlesen. Erwartung: Titel
   werden mit Laufzeit/Kapiteln gelistet, keine Schutz-Meldung; im Job-Protokoll
   erscheint ggf. ein `DVDCSS_METHOD`-Retry.
4. Disc mit einem gezielt zerkratzten Titel: Analyse läuft weiter, Warnung nennt den
   betroffenen Titel.
5. FFmpeg ohne libdvdcss (Ordner ohne DLL) konfigurieren: Status warnt, Disc liefert
   die Meldung „… die Entschlüsselung ist fehlgeschlagen …“.
6. Installer bauen und `scripts/verify-bundle.ps1` prüfen: `libdvdcss-2.dll` liegt
   neben `plattenbau-app.exe`.

## Erkenntnisse für Folge-Agenten

- Der ausgelieferte gyan.dev-Build enthält libdvdcss **statisch** (Marker
  `DVDCSS_METHOD` im Binary). Die zusätzliche DLL ist nur für fremde Builds nötig;
  `has_css_support` erkennt beides, `with_dll_path` hängt den App-Ordner an `PATH`.
- `CommandSpec.env` ist der einzige Weg, libdvdcss zu steuern; `merge()` überträgt
  Umgebung samt Argumenten, damit `input_with_range` in Export, Staging und Encoding
  identisch wirkt.
- Retry-Reihenfolge bewusst: Standard → `key` → `title`. `title` ist der
  Known-Plaintext-Angriff und funktioniert auch bei Regionskonflikt; er ist langsam.
- `Title.css_method` wird mit serialisiert (`cssMethod`), damit die GUI den Titel
  unverändert zurückgeben kann.
- Ein teilweise unlesbarer Datenträger liefert jetzt Titel + Warnungen statt Abbruch;
  `CopyProtected` nur, wenn kein Titel lesbar ist.
- Tauri-`externalBin` erwartet `.exe`-Dateien; die DLL wird deshalb als `resources`-
  Eintrag mit Ziel `libdvdcss-2.dll` neben die App-Exe gebündelt.
- Die DLL stammt aus dem MSYS2-Paket (nur KERNEL32/msvcrt/SHELL32 als Importe,
  kompatibel mit MSVC-FFmpeg). VLC-Archive enthalten sie nicht mehr.
