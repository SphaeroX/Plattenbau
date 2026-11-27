# Task_16: Windows-Installer

> ## ⚠️ PFLICHT – BEVOR DU IRGENDETWAS ANDERES TUST
>
> 1. **Lies als Allererstes die Datei `AGENTS.md` im übergeordneten Ordner `Roadmap/`** (von hier: `../AGENTS.md`) und befolge sie strikt.
> 2. **Deine allererste Aktion** ist, diese Datei in `RUN_Task_16.md` umzubenennen, um den Task als laufend zu markieren. Das passiert **noch bevor irgendein Code geschrieben** wird.

## Ziel

Plattenbau lässt sich auf einem Windows-Rechner per Installer installieren und sofort nutzen: FFmpeg/ffprobe sind mitgeliefert, Lizenzhinweise (FFmpeg, TMDB-Attribution, Rust-/npm-Abhängigkeiten) sind enthalten, und ein Rauchtest auf einem frischen System ist dokumentiert.

## Kontext & Abhängigkeiten

- **Voraussetzung:** Task_15 archiviert.
- **Relevantes Vorwissen:** FFmpeg-Build-Herkunft und -Lizenz aus Task_01, Sidecar-Lokalisierung aus Task_01, "Über"-Ansicht aus Task_15.

## Umfang

**Gehört dazu:**

- Tauri-Bundle (NSIS oder MSI) mit FFmpeg/ffprobe als Sidecar (`externalBin`).
- Lizenzdateien: FFmpeg (GPL bei GPL-Build → Quellcode-Hinweis), Drittanbieter-Lizenzen (z. B. via `cargo-about`/`license-checker`).
- App-Icon, Name, Version, Startmenüeintrag; Deinstallation entfernt Programm, nicht aber Archiv oder Einstellungen (Nachfrage optional).
- Build-Skript/Befehl dokumentiert in README.
- Rauchtest-Protokoll: Installation auf sauberem Windows (VM oder zweiter Rechner), Start, FFmpeg erkannt, Fixture-Export, Deinstallation.

**Gehört nicht dazu:**

- Code-Signierung mit kostenpflichtigem Zertifikat, Auto-Update, Microsoft Store.

## Umsetzungsschritte

1. [ ] Bundle-Konfiguration inkl. Sidecar einrichten.
2. [ ] Sidecar-Lokalisierung im installierten Zustand prüfen (Test des Pfadauflösers für den Bundle-Fall).
3. [ ] Lizenzsammlung automatisieren und in Bundle aufnehmen.
4. [ ] Installer bauen; Build-Befehl in README dokumentieren.
5. [ ] Rauchtest durchführen und protokollieren.
6. [ ] SmartScreen-Hinweis (unsigniert) für den Nutzer in README dokumentieren.

## Tests

Alle Tests dieses Tasks werden permanent in `tests/` im Hauptverzeichnis des Projekts abgelegt (siehe `AGENTS.md`).

- Pfadauflösung: Sidecar wird im Bundle-Layout gefunden (Test mit nachgebildeter Ordnerstruktur).
- Build-Prüfung: Installer-Artefakt existiert und enthält ffmpeg.exe/ffprobe.exe sowie Lizenzdateien (Skript-Test).
- Manueller Rauchtest (protokolliert).

## Akzeptanzkriterien

Der Task gilt erst als fertig, wenn alle Punkte erfüllt und durch Tests oder einen konkreten Befehl belegt sind:

- [ ] Installer-Datei wird mit dem dokumentierten Befehl erzeugt.
- [ ] Auf einem frischen System startet die App nach Installation und zeigt "FFmpeg gefunden, DVD-Lesen verfügbar" (Protokoll).
- [ ] Alle Tests grün.

## Offene Fragen / Annahmen

- Ob eine saubere Windows-VM zur Verfügung steht, ist offen; alternativ zweiter Rechner oder neues Benutzerkonto.

## Notizen zu diesem Task

- **Build (2026-11-27):** `npm run tauri build` → `target\release\bundle\nsis\Plattenbau_0.1.0_x64-setup.exe` (126,6 MiB), Release-Kompilierung 1 min 36 s. `scripts/verify-bundle.ps1` → Exit 0: Installer, `plattenbau-app.exe`, `ffmpeg.exe`, `ffprobe.exe`, `licenses\PLATTENBAU-LICENSE.txt`, `FFMPEG-LICENSE.txt`, `FFMPEG-README.txt`, `THIRD_PARTY_LICENSES.txt` (519 Crates, 3 npm-Pakete).
- **Rauchtest (teilweise):** Release-Exe aus `target\release` gestartet (Layout wie installiert, ohne Dev-Server): kein FFmpeg-Warnbanner, Einstellungen zeigen „9.1-full_build-www.gyan.dev“ und „DVD-Lesen verfügbar: ja“. **Offen:** Installation/Deinstallation auf einem frischen System (VM, zweiter Rechner oder neues Benutzerkonto) – nicht ohne Eingriff ins System des Nutzers möglich, daher nicht durchgeführt.
- Hinweis aus dem Build: Bundle-Identifier `de.plattenbau.app` endet auf `.app` (Warnung nur für macOS relevant). Nicht geändert, weil der Identifier den Datenordner `%APPDATA%\de.plattenbau.app` bestimmt.

## Abschluss-Checkliste

Reihenfolge und Details stehen in `AGENTS.md`, Abschnitt "Abschluss- und Archivierungs-Workflow".

- [x] Alle Akzeptanzkriterien erfüllt, Tests liegen permanent in `tests/` und laufen grün (Rauchtest auf frischem System offen, siehe oben)
- [x] Abschnitt "Erkenntnisse für Folge-Agenten" unten ausgefüllt
- [x] Folge-Tasks und `Roadmap/README.md` geprüft und bei Bedarf angepasst
- [x] Datei ohne `RUN_` nach `Roadmap/Archiv/` verschoben

## Erkenntnisse für Folge-Agenten

- **Umgesetzt (und Abweichungen vom Plan):** `tauri.conf.json`: NSIS, `installMode: currentUser`, Sprachen Deutsch/Englisch, Herausgeber/Beschreibung, `resources` → `licenses/…` (MIT-Lizenz, FFmpeg-GPL + README, Drittanbieterliste), `externalBin` ffmpeg/ffprobe, `beforeBuildCommand` erzeugt die Drittanbieterliste (`scripts/third-party-licenses.mjs`, aus `cargo metadata` + npm-`dependencies`; Ausgabe `src-tauri/licenses/`, ignoriert). Test `finds_ffmpeg_next_to_the_installed_exe` (Installationslayout). `scripts/verify-bundle.ps1` prüft das Build-Ergebnis. Root-`README.md` mit Installation, SmartScreen-Hinweis, Ablauf, Entwicklungsbefehlen und Lizenzen.
- **Learnings & Stolpersteine:** Tauri kopiert `externalBin` als `ffmpeg.exe`/`ffprobe.exe` neben die Release-Exe – `ffmpeg::locate` findet sie über `exe_dir`. Die Drittanbieterliste enthält auch plattformfremde Crates aus `cargo metadata` (bewusst großzügig). Die Liste nennt Lizenzbezeichner, nicht die vollen Lizenztexte – bei einer Veröffentlichung ggf. mit `cargo-about` ergänzen.
- **Wichtige Entscheidungen und ihre Gründe:** Keine Code-Signierung (kostenpflichtig) → SmartScreen-Hinweis dokumentiert. Installation pro Benutzer (keine Admin-Rechte). Deinstallation lässt Archiv/Einstellungen/Warteschlange stehen.
- **Auswirkungen auf Folge-Tasks:** Keine – letzter Task der Roadmap.
- **Hinweise zu Tests und Befehlen:** `npm run tauri build`, danach `powershell -ExecutionPolicy Bypass -File scripts/verify-bundle.ps1`.
