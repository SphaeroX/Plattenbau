# Kopierschutz-Audit: Plattenbau vs. DVDFab

Stand: 2026-12-16, Commit `329936e` (v0.6.9), Repo `/Users/manuel/Projekte/plattenbau`.
Nur Analyse, kein Eingriff in den Code.

## 1. Was heute implementiert ist

### DVD

| Schutzsystem                   | Status                                                                                      | Beleg im Code                                                    |
| ------------------------------ | ------------------------------------------------------------------------------------------- | ---------------------------------------------------------------- |
| CSS                            | entschlüsselt, libdvdcss statisch + `libdvdcss-2.dll`, Methoden `default` → `key` → `title` | `core/src/dvd/mod.rs`, `core/src/dvd/css.rs`                     |
| RCE (Region-Check-Schutz)      | über libdvdcss erledigt                                                                     | `core/src/dvd/mod.rs`                                            |
| Regionalcode                   | beim Rippen irrelevant, libdvdcss prüft nicht                                               | `docs/bluray.md`                                                 |
| ARccOS / PuppetLock / RipGuard | Erkennung, fehlertolerantes Lesen, sektorgenaue Rettung                                     | `core/src/drives.rs`, `core/src/rescue/*`, `core/src/dvd/css.rs` |
| CORE X2                        | nur generische Fehlertoleranz, keine eigene Erkennung                                       | –                                                                |
| UOPs, APS, CPPM/CPRM, DVD-VR   | nicht behandelt                                                                             | –                                                                |

### Blu-ray / UHD

| Schutzsystem                                               | Status                                                                                                                                             | Beleg im Code                                                         |
| ---------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------- |
| AACS 1.0                                                   | Disc-ID = SHA-1 über `AACS/Unit_Key_RO.inf`, VUK/Unit-Keys aus KEYDB, libaacs                                                                      | `core/src/bluray/aacs.rs`, `keydb.rs`, `mod.rs`                       |
| KEYDB                                                      | Parser, Zusammenfassung, manueller Komplett-Download (ZIP, 66 MB, 190k Einträge), atomares Ersetzen                                                | `core/src/bluray/keydb.rs`, `setup.rs`                                |
| BD+                                                        | Erkennung über `BDSVM/*.svm`, Material-Status (VM `vm0` / Tabellen `convtab`), libbdplus, Warnung bei fehlendem Material                           | `core/src/bluray/bdplus.rs`                                           |
| BD+-Generation                                             | **keine** Prüfung, kein Abruf von `bdplus_get_code_gen`                                                                                            | –                                                                     |
| Playlist-Verschleierung / Screen Pass                      | Heuristik (Gruppen gleich langer Playlists), `disc.inf`, HDMV-`PlayPL`-Befehle aus `MovieObject.bdmv`, Handauswahl + Overrides in `playlists.json` | `core/src/bluray/obfuscation.rs`                                      |
| BD-J                                                       | wird nicht ausgeführt (kein Java)                                                                                                                  | `docs/bluray.md`                                                      |
| UHD / AACS 2.x                                             | Erkennung über MKB-Typ / `Content000.cer`, Bus-Encryption-Gate, Unit-Key-Lookup, LibreDrive-Zustand nur über MakeMKV-Robotmeldungen                | `core/src/bluray/uhd.rs`                                              |
| MakeMKV                                                    | optionales Backend `auto` / `libbluray` / `makemkv`, Info- und Rip-Kommandos                                                                       | `core/src/bluray/makemkv.rs`                                          |
| Laufende Entschlüsseler (AnyDVD, Passkey, Xreveal, DVDFab) | Erkennung + „transparent lesen“ über `BluraySegments`                                                                                              | `core/src/bluray/decrypter.rs`                                        |
| ISO                                                        | nur Öffnen über FFmpeg, Playlists ≥ 3 min, **keine Disc-ID**, kein AACS-/BD+/UHD-Preflight, keine Kapitel/Sprachen                                 | `core/src/source/mod.rs` Z. 1612 ff., `core/src/bluray/mod.rs` Z. 430 |
| 3D / MVC                                                   | 3D-Marker in der Struktur, kein Export                                                                                                             | `core/src/bluray/mod.rs` Z. 547                                       |

### Prüfstand

- Entwicklungsrechner hat **kein optisches Laufwerk**.
- `docs/bluray-verification.md`: Matrix (20 Discs) ist **komplett leer**.
- Ein einziger dokumentierter Test mit echter CSS-DVD (Two and a Half Men S1 D1).
- Alle Blu-ray-Aussagen sind gegen Dateiformate/Fixtures getestet, **nie gegen eine gekaufte Disc**.

## 2. Was gegenüber DVDFab fehlt

### P0 – Voraussetzung, um „mindestens so gut“ überhaupt zu sagen

1. **Blu-ray-Prüfmatrix leer.** Solange keine echte AACS-, BD+- und ScreenPass-Disc gelaufen ist, ist die Abdeckung unbelegt.
2. **Keine automatische Schlüsselbeschaffung (DVDFab Cloud Decryption Service).** DVDFab liefert Keys für neue Discs in 5–10 s über seinen Cloud-Dienst. Plattenbau kennt nur den manuellen Komplett-Download der KEYDB. Es fehlt ein Lookup **nur nach Disc-ID** (FindVUK-Online-DB oder eigener Dienst) und ein Weg, einen frisch ermittelten Key in die KEYDB zu schreiben.
3. **ISO-Blindheit bei AACS.** Für `BlurayIso` wird `disc_id = None` gesetzt und der Nutzer ausdrücklich vertröstet („AACS/BD+ lassen sich erst beim Öffnen des Images feststellen“). Es gibt keinen UDF-Parser im Projekt, also keine Disc-ID, keine AACS-/BD+/UHD-Marker, keinen Key-Preflight und keine Kapitel/Sprachen aus einem ISO. DVDFab behandelt ISO wie eine eingelegte Disc.

### P1 – Abdeckungslücken Blu-ray/UHD

4. **BD+-Generation unbekannt.** libbdplus exportiert `bdplus_get_code_gen` / `bdplus_get_code_date`; Plattenbau liest beides nicht und warnt nicht. DVDFab entschlüsselt nach eigenen Angaben bis zur 15. BD+-Generation (Community-Berichte nennen „gen21“). Ob libbdplus 0.2.0 die aktuellen Generationen noch mitnimmt, ist offen — die App erkennt den Fall nicht einmal.
5. **AACS v82 / neue MKB-Versionen.** MakeMKV unterstützt AACS v82 seit 1.18.0 (04/2025); libaacs 0.12.0 ist älter. Bei fehlendem MakeMKV bleibt nur eine Warnung, kein eigener Weg. Ein Host-Zertifikat-/VID-Pfad (VUK selbst berechnen) fehlt komplett; der Zustand „Zertifikat gesperrt“ wird nicht modelliert.
6. **UHD bleibt deutlich dahinter.** Kein eigener LibreDrive-Zugriff (nur MakeMKV-CLI), keine SDF-/Mikrocode-Behandlung, kein Firmware-Downgrade/Crossflash-Helfer (DVDFab UHD Drive Tool), kein Bus-Encryption-/RDK-Handling, keine AACS-2.1-Detailerkennung, keine Cloud-Unit-Keys. Unit Keys nur aus der KEYDB.
7. **BDAV und 4K-BDAV** (Recorder-Aufnahmen, teils AACS/CPRM-verschlüsselt) sind weder Quelle noch Thema. DVDFab Passkey unterstützt beides.
8. **3D-Blu-ray (MVC) / 3D BD+**: nur Marker, kein Export.
9. **CPPM / CPRM** (DVD-Audio, DVD-VR) und **DVD-VR als Quelle**: fehlen.
10. **Cinavia**: weder Entfernung (dokumentiertes Non-Goal, für Jellyfin/Kodi ohne Wirkung) noch Erkennung/Warnung. DVDFab hat ein eigenes CinaviaRemoval-Modul.
11. **UOPs, BD-Live, APS**: nicht umgesetzt. Für reines Archivieren in MKV ohne Bedeutung, für 1:1-Kopien/Player schon (DVDFab entfernt sie).
12. **`disc.inf` wird nur gelesen, nie geschrieben.** Andere Tools (und der eigene transparente Pfad) könnten von einer von Plattenbau erzeugten Playlist-Datei profitieren.
13. **MakeMKV-Backend unvollständig**: kein `backup --decrypt`, kein Key-Export in die KEYDB, kein ISO (MakeMKV kann keins öffnen), LibreDrive-Status nur aus Robot-Text.

### P2 – DVDFab-Funktionen außerhalb des Archiv-Ziels

14. **1:1-Disc-Kopie** (DVD9/DVD5, BD50/BD25, BD100) samt ISO-Ausgabe und Brennen.
15. **Kompression auf Rohling** (DVD9→DVD5, BD50→BD25, BD100→BD50/25).
16. **Menü-Erhalt, BD-J-Menü, Creator-Modul** (Brennen beliebiger Videos mit Menüs).
17. **Player-Region entsperren** (Plattenbau ist kein Player).

## 3. Wo Plattenbau gleichzieht oder besser ist

- **DVD**: CSS + RCE + ARccOS/RipGuard/PuppetLock auf Augenhöhe; der Rettungsmodus (Lücken, Segment-Neustart, sektorgenau) geht über DVDFab hinaus.
- **Blu-ray**: AACS + BD+ + ScreenPass sind vorhanden, solange KEYDB und BD+-Material liegen. Ehrliche Fehlermeldungen, Diagnose und der Verzicht auf Cloud-/Prozesszwang sind ein Plus.
- **Optional MakeMKV**: kein Zwang zu Shareware, wenn die freien Wege tragen.

## 4. Vorschlag für die Reihenfolge

1. **UDF-Mini-Leser für ISO**: `AACS/Unit_Key_RO.inf`, `AACS/MKB_RO.inf`, `AACS/Content000.cer`, `BDSVM/*.svm` aus dem Image lesen → Disc-ID, BD+/UHD-Marker, Key-Preflight; dazu Kapitel/Sprachen aus der Playlist. Reine Software, mit Fixtures testbar (TDD).
2. **Schlüssel-Lookup nach Disc-ID** (Online-DB) + „Key in KEYDB übernehmen“, statt 66-MB-Download.
3. **BD+-Generation** über `bdplus_get_code_gen` aus libbdplus + klare Warnung „Generation X nicht unterstützt“ + automatisierte Materialbeschaffung.
4. **UHD**: LibreDrive-Erkennung ohne MakeMKV, Firmware-Checkliste (Doku), Bus-Encryption-Fehlerklassen.
5. **ISO-Export / 1:1-Klon** (nur unverschlüsselte bzw. bereits entschlüsselte Strukturen) — baut auf dem vorhandenen „Disc-Struktur exportieren“ auf.
6. **Cinavia-Erkennung** als Warnung (ohne Entfernung).
7. **3D/MVC, BDAV, CPRM** nur bei tatsächlichem Bedarf.
