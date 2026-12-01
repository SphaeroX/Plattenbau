# Blu-ray und UHD: Recherche, Recht und Umsetzungsplan

> Wann lesen: vor Arbeiten an Blu-ray-/UHD-Unterstützung, an Entschlüsselung oder an der Fähigkeitsanzeige.

Stand der Recherche: 2026-12-01. Dieses Dokument beschreibt den Ist-Zustand, die
technischen Möglichkeiten und die daraus abgeleitete stufenweise Umsetzung. Es
ist **kein** Versprechen auf vollständige Abdeckung.

## 1. Ziel und Abgrenzung

Plattenbau soll neben CSS-geschützten DVDs auch kommerzielle Blu-rays (BD-ROM)
und perspektivisch UHD-Blu-rays so weit entschlüsseln, dass eigene Discs als
digitale Sicherung archiviert werden können. Maßstab sind Programme wie DVDFab,
MakeMKV und AnyDVD: Disc einlegen, richtig erkennen, entschlüsseln, verlustfrei
oder komprimiert archivieren.

Nicht Teil dieses Ausbaus:

- Menü-/BD-J-Wiedergabe. Plattenbau wählt Playlists direkt; Blu-ray-Menüs werden
  nicht ausgeführt.
- Cinavia-Entfernung. Cinavia ist ein Audio-Wasserzeichen und wird beim Rippen
  nicht „entfernt“; Jellyfin/Kodi stören sich nicht daran.
- Ein eigener Dateisystem-/UDF-Filtertreiber wie bei AnyDVD oder DVDFab Passkey.
- Kopieren von Disc-Menüs, Bonusmaterial-Aufbereitung, Brennen.

## 2. Ausgangslage: legale Privatkopie

Plattenbau macht **legale Privatkopien eigener Discs** – dieselbe Ausgangslage
wie bei DVDFab, MakeMKV oder AnyDVD. Dafür müssen CSS, AACS und BD+ entschlüsselt
werden; das ist bei diesen Programmen etablierte Praxis, und Plattenbau nutzt
dieselben offenen Verfahren und Bibliotheken. Keine Rechtsberatung, keine
Garantie auf Abdeckung: Was Laufwerk und Schlüssellage nicht hergeben, wird
verständlich erklärt.

Belegt wird die Abdeckung mit einer eigenen Prüfmatrix (20 Discs, Sichtprüfung der
ersten zwei Minuten): [bluray-verification.md](bluray-verification.md). Für
Supportfälle gibt es den anonymisierbaren Bericht in den Einstellungen
(`bluray_diagnostics`) und `scripts/bluray-diagnostics.ps1`; beide lesen nur und
enthalten keine Schlüssel.

### Fremdmaterial und Lizenzen

- **Schlüssel sind Tatsachen.** `KEYDB.cfg` enthält Disc-IDs, VUKs und teils
  Unit Keys; libaacs selbst liefert keine Schlüssel. Die Datenbank wird von der
  Community (FindVUK) gepflegt. Es gibt keine Garantie auf Vollständigkeit oder
  dauerhafte Verfügbarkeit.
- **BD+-VM-Dateien und Konvertierungstabellen** sind ebenfalls Fremdmaterial.
  Ihre Lizenz ist nicht abschließend geklärt; sie werden deshalb separat
  beschafft und nicht als Projekteigentum ausgegeben.
- **Bibliotheken:** libbluray (LGPL-2.1), libaacs und libbdplus (LGPL-2.1+)
  dürfen unverändert mitgeliefert werden, wenn Lizenztexte und Quellenhinweis
  beiliegen. libdvdcss (GPL-2+) und FFmpeg (GPL) sind bereits so geregelt.
- **MakeMKV** ist Shareware: Blu-ray-Entschlüsselung ist kostenpflichtig
  (derzeit 80 USD, Dauerlizenz), die Beta ist zeitweise kostenlos. Die EULA
  erlaubt die Weitergabe unveränderter Binärdateien; Plattenbau kann MakeMKV
  optional als installierte Fremdsoftware nutzen, ohne es zu bündeln.
- **DVDFab Passkey / Xreveal / AnyDVD** sind kommerzielle Hintergrund-
  Entschlüsseler. Eine Integration beschränkt sich auf Erkennung und
  Zusammenarbeit, nicht auf Nachbau.

Konsequenz für die App: verständlicher Hinweis, dass Blu-ray-Entschlüsselung
auf Community-Schlüsseln und optionaler Fremdsoftware beruht, und dass
fehlende Schlüssel kein Fehler von Plattenbau sind.

## 3. Schutzsysteme und ihre Wirkung beim Rippen

| System                                                   | Wirkung                                                               | Relevanz für Plattenbau                                                |
| -------------------------------------------------------- | --------------------------------------------------------------------- | ---------------------------------------------------------------------- |
| DVD CSS                                                  | Verschlüsselt Sektoren; Regionscode                                   | gelöst (libdvdcss, Task_17)                                            |
| DVD RCE                                                  | Manipulierte Regionsabfrage                                           | von libdvdcss umgangen; kein Extra-Aufwand                             |
| DVD ARccOS / PuppetLock / RipGuard                       | Absichtlich unlesbare Sektoren, überlappende Zellen, falsche VTS      | Titel lesen teilweise, Aussetzer; braucht Fehlertoleranz und Warnungen |
| DVD/BD-Regionscode                                       | Spieler-/Software-seitig                                              | beim Rippen irrelevant; libbluray/libdvdcss prüfen nicht               |
| BD-ROM Mark + Volume ID (VID)                            | VID nur über Laufwerks-Handshake                                      | nur nötig, wenn VUK fehlt; ISO ohne Laufwerk hat keine VID             |
| AACS 1.0 (MKB, Geräte-/Processing-Key, Medien-/Unit-Key) | Verschlüsselt Titel; Sperrlisten                                      | Kern von Blu-ray; lösbar über VUK in KEYDB                             |
| AACS Host Certificate                                    | Liefert VID an das Laufwerk                                           | eingebettet in libaacs; wird dauerhaft gesperrt, VUK bleibt stabil     |
| BD+                                                      | VM patcht Videostreams; Generationen 1–7                              | ohne VM/Tabellen Bildfehler; lösbar mit VM oder gecachten Tabellen     |
| Playlist-Verschleierung / Screen Pass                    | Hunderte falsche `.mpls`, nur BD-J kennt die richtige                 | braucht Heuristik, `disc.inf` oder Handauswahl                         |
| Cinavia                                                  | Audio-Wasserzeichen                                                   | beim Rip irrelevant, Standalone-Player ggf. stumm                      |
| AACS 2.x (UHD)                                           | Unit Keys pro Disc, Bus Encryption, kein öffentliches Host-Zertifikat | deutlich härter; braucht KEYDB-Unit-Keys oder LibreDrive               |
| BD+ bei UHD                                              | kommt vor                                                             | wie BD+, zusätzlich AACS-2-Hürde                                       |

## 4. Was mit offenen Komponenten geht

### libbluray

- Ist im ausgelieferten FFmpeg bereits einkompiliert (`--enable-libbluray`),
  das `bluray:`-Protokoll ist vorhanden.
- Liest Playlists, Clip-Informationen und Strukturen auch ohne Schlüssel.
  Playlist-Metadaten (Länge, Spuren, Kapitel) sind damit ermittelbar; das
  Öffnen der Ströme scheitert ohne Schlüssel.
- Lädt libaacs und libbdplus zur Laufzeit per `dlopen`/`LoadLibrary`.
- FFmpeg-Optionen: `-playlist N`, `-angle N`, `-chapter N`; Eingabe
  `bluray:<Laufwerk|Ordner|ISO>`. Ohne `-playlist` wird die längste Playlist
  gewählt; dabei listet FFmpeg im Log alle Playlists ab drei Minuten als
  `playlist 00800.mpls (1:23:45)` auf.
- Hinter `bluray:` sieht FFmpeg einen nackten Transportstrom: **keine
  Kapitel, keine Sprach-Tags**. Beides steht nur in der Playlist.
- libbluray führt **keine** BD-J-Menüs aus, wenn kein Java vorhanden ist. Für
  das Rippen ist das unkritisch, für die Playlist-Wahl aber ein Nachteil.

### libaacs

- Liest `KEYDB.cfg` aus dem Konfigurationsordner: unter Windows
  `%APPDATA%\aacs\KEYDB.cfg` (pro Benutzer) bzw. `%ProgramData%\aacs` (systemweit).
  Ein `AACS_HOME`-Patch existiert, betrifft in 0.12.0 aber nur macOS/Linux.
- Braucht pro Disc nur den VUK (oder Unit Keys) aus der KEYDB. Fehlt der
  Eintrag, kann es mit eigenem Host-Zertifikat und der VID des Laufwerks
  rechnen – sofern das Zertifikat nicht gesperrt ist und das Laufwerk die MKB
  akzeptiert.
- Ist der VUK bekannt, ist die Disc entschlüsselbar, unabhängig von
  Laufwerks-Region und Zertifikatssperren.
- Erkennt unverschlüsselte Discs (Null-Datei) und überspringt AACS.

### libbdplus

- Führt die BD+-VM aus oder nutzt gecachte Konvertierungstabellen.
- Sucht unter Windows `%APPDATA%\bdplus`; VM-Dateien unter `vm0\`, Tabellen
  unter `convtab\`.
- Tabellen sind an den Medien-Key gebunden und ersetzen die VM; Menüs
  funktionieren damit nicht, für Rips ist das egal.
- Ohne VM und ohne Tabelle liefert FFmpeg **scheinbar erfolgreiche**, aber
  sichtbar fehlerhafte Bilder. Das muss die App erkennen und melden.

### KEYDB / FindVUK

- Die FindVUK-Online-Datenbank hatte im Mai 2025 rund 164.000 Einträge, davon
  nicht alle mit VUK. Sie wächst, ist aber nicht vollständig; neue Discs können
  fehlen.
- Bezug: `http://fvonline-db.bplaced.net/fv_download.php?lang=eng`
  (`keydb_eng.zip`); inzwischen auch über HTTPS erreichbar, gelegentlich
  überlastet. Spiegel: `https://bluray.beandog.org/findvuk`.
- Die Datei ist groß und ändert sich häufig; sie wird nicht ins Repo gelegt,
  sondern zur Laufzeit nach `%APPDATA%\aacs\KEYDB.cfg` geladen. Eine schon
  vorhandene KEYDB (VLC, FindVUK, MakeMKV-Nutzer) wird übernommen.
- Disc-ID ist der SHA-1 über `AACS/Unit_Key_RO.inf` (40 Hexzeichen). Die
  FindVUK-Datei schreibt sie mit `0x`-Präfix; der Parser akzeptiert beides.
  Damit lässt sich vor dem Entschlüsseln ehrlich prüfen, ob ein VUK/Unit-Key
  vorliegt.

### Beschaffung und Ablage

- `scripts/fetch-bluray.ps1` holt das KnugiHK-Release
  `0.12.0-0.2.0-20260715` (LGPL, x64) über HTTPS, prüft die SHA-256 des Archivs
  vor dem Entpacken, nimmt ausschließlich `winx64\` und prüft den
  PE-Maschinentyp. Ergebnis: `libaacs.dll`, `libbdplus.dll`,
  `AACS-LICENSE.txt`, `BDPLUS-LICENSE.txt` in `src-tauri/binaries/`. Die
  Lizenzdateien nennen Release, URL, Prüfsumme, Quelle und enthalten den
  vollständigen Lizenztext.
- `scripts/fetch-keydb.ps1` schreibt nach `%APPDATA%\aacs\KEYDB.cfg`, atomar
  über `.part` mit `Move-Item`, alte Datei als `.bak`. Stand 12/2026: rund
  190.000 Einträge, 66 MB, ZIP etwa 23 MB. `-IfStaleDays 14` überspringt
  frische Dateien. Die Quelle ist HTTPS-first (englisch, dann deutsch);
  `https://bluray.beandog.org/findvuk` bleibt als dritter Versuch, ist aber
  zeitweise offline (12/2026: HTTP 521).
- In der App erledigt `bluray::setup::download_keydb` dasselbe über den
  `HttpClient`: Größenlimit 512 MiB, ZIP wird entpackt, mindestens eine gültige
  Zeile verlangt, sonst bleibt die alte Datei stehen. Der Command
  `bluray_keydb_update` läuft nur auf Knopfdruck und meldet die Einträge.
- Alles funktioniert offline weiter: DLLs liegen lokal, eine vorhandene KEYDB
  wird unverändert gelesen. Nur ein Update braucht Netz.

## 5. Was nur kommerzielle Wege können

- **UHD mit Bus Encryption** braucht einen entsperrten Laufwerkszugriff
  (LibreDrive, RDK-Handshake) oder gerippte Unit Keys mit passendem
  Laufwerkszustand. libbluray/libaacs allein kommen an vielen UHD-Discs nicht
  vorbei. Ein öffentliches AACS2-Host-Zertifikat gibt es nicht.
- **LibreDrive** ist eine MakeMKV-Funktion; sie schaltet u. a. Bus Encryption
  ab und erlaubt UHD-Rohzugriff. Sie ist nicht als freie Bibliothek verfügbar.
- **AACS v82** (seit Frühjahr 2025) wird von MakeMKV nicht überall unterstützt;
  die Lage ändert sich. UHD bleibt experimentell.
- **Playlist-Verschleierung** löst DVDFab/AnyDVD über die BD-J-Ausführung; freie
  Wege brauchen Heuristik, `disc.inf` oder manuelle Wahl.
- **Hintergrund-Entschlüsseler** (Passkey, AnyDVD, Xreveal) machen die Disc für
  alle Programme transparent lesbar. Das ersetzt keine Integration, ist aber
  ein guter Fallback und liefert bei AnyDVD/Xreveal `disc.inf` mit korrekter
  Playlist.

## 6. Empfohlene Architektur

Kein monolithischer „Decrypter“, sondern eine Schicht mit ehrlichem
Fähigkeitsmodell:

1. **Erkennung** unterscheidet DVD- und Blu-ray-Quellen (Ordner, ISO, Laufwerk)
   und liest Disc-Merkmale (AACS, BD+, MKB-Version, Disc-ID) ohne Schlüssel.
2. **Playlist-Modell**: eigene MPLS-Auswertung liefert Titel, Längen, Kapitel,
   Spuren und Segmentkarten. Damit ist die Analyse auch ohne Schlüssel möglich.
   Der Parser (`bluray::mpls`) folgt dem echten Dateiaufbau, wie ihn libbluray
   (`mpls_parse.c`) liest: Versionen `0100`/`0200`/`0300` (UHD), PlayItem mit
   Winkelblock (Flag-Byte plus 10 Byte je Zusatzwinkel), STN-Tabelle mit zwei
   reservierten Bytes, sieben Zählern und fünf reservierten Bytes, Streams als
   `stream_entry` + `stream_attributes` (Art aus dem Coding-Typ), PlayListMark
   mit 32-Bit-Länge. Kapitelzeiten sind relativ zum Playlist-Anfang: Längen der
   vorherigen PlayItems plus Abstand zur IN-Zeit des eigenen Clips. Eine
   beschädigte STN-Tabelle kostet nur die vorläufige Spurliste, nicht den Titel.
   Test-Fixtures baut `tests/common` (`mpls_bytes`, `mpls_blob`) in genau
   diesem Aufbau.
3. **Fähigkeitsstufen** pro Installation: `keine`, `nur Metadaten`, `AACS`,
   `AACS+BD+`, `vollständig`. Zusätzlich pro Disc: Schlüssel vorhanden, BD+
   nötig, BD+ nutzbar, verschleiert. Die Stufe wird nie schöngeredet.
4. **Entschlüsselung** läuft ausschließlich über FFmpegs `bluray:`-Protokoll mit
   libaacs/libbdplus; kein eigener Krypto-Code. DLLs liegen neben der App, der
   App-Ordner wird dem `PATH` vorangestellt (wie bei libdvdcss).
5. **Konfiguration** liegt in `%APPDATA%\aacs` bzw. `%APPDATA%\bdplus`, also dort,
   wo libaacs/libbdplus ohnehin suchen. Schlüssel werden nie geloggt.
6. **Fallbacks**: fehlender VUK → verständliche Meldung mit Disc-ID und
   KEYDB-Aktualisierung; BD+ ohne VM/Tabelle → Warnung; obfuskierte Playlists →
   `disc.inf`, Heuristik, Handauswahl. Sofern installiert, dient MakeMKV als
   zweites Backend (Abschnitt 6a).
7. **UHD** ist eine eigene Stufe und setzt auf MakeMKV/LibreDrive bzw. Unit Keys.

### 6a. Optionales MakeMKV-Backend

MakeMKV wird nicht mitgeliefert, sondern nur erkannt (`makemkvcon64.exe` /
`makemkvcon.exe` in `%ProgramFiles%\MakeMKV`, `%ProgramFiles(x86)%\MakeMKV`,
`PATH`). Einstellung `bluray_backend`:

- `auto`: libbluray zuerst. Fehlen Schlüssel oder BD+-Material oder bleibt nach
  allen Versuchen kein Titel lesbar, wird MakeMKV einmal als Ausweichweg genutzt
  und die Warnung nennt den Grund.
- `libbluray`: nur der freie Weg, MakeMKV bleibt unangetastet.
- `makemkv`: Analyse und Export ausschließlich über `makemkvcon`
  (`--robot info disc:<n>`, `--robot mkv disc:<n> <t> <ziel>`); Titel erscheinen
  mit `MKV`-Kennzeichnung, Playlist und Quelle aus der Roboterausgabe.

Grenzen: ISO-Abbilder öffnet MakeMKV nicht, dort bleibt es beim freien Weg.
`makemkvcon mkv <quelle> <titel> <zielordner>` nimmt einen Zielordner und
benennt die Datei selbst. Rippen legt deshalb den Arbeitsordner
`<ziel>.mkv.part` an, übernimmt die dort geschriebene MKV bei Erfolg als Ziel
und löscht den Ordner; Abbruch und Fehler löschen ihn ebenfalls, liegen
gebliebene Arbeitsordner räumt `archive::cleanup_parts` weg. Der Fortschritt
kommt aus `PRGV:aktuell,gesamt,max` (Gesamtbalken gegen `max`), Fehlertexte aus
der letzten `MSG`-Zeile, weil makemkvcon im Robot-Modus nichts auf stderr
schreibt. Wird nur ein Teilbereich gebraucht, landet der ungeschnittene Rip
in `<ziel>.rip.part` und erst der FFmpeg-Schnitt unter dem Zielnamen; ein
Abbruch beim Schneiden hinterlässt so keine vollständige Datei unter falschem
Namen. Komprimierte Profile lesen die gerippte Datei wie
jede andere Quelldatei, ein zusätzliches `backup --decrypt` gibt es noch nicht.
MakeMKV ist Shareware (Blu-ray-Entschlüsselung kostenpflichtig, Trial zeitweise
frei, Lizenzstand sichtbar in Statuskarte und Diagnose); es kontaktiert eigene
Server, Schlüssel verlassen den Rechner nicht im Klartext.

Verworfene Alternativen:

- Eigene AACS-Krypto in Rust: viel Code, MKB-Walk, AES, Sperrlistenpflege; der
  Nutzen gegenüber libaacs ist gering.
- Kernel-/Dateisystemtreiber: hoher Aufwand, Treibersignierung, Konflikte.
- Nur MakeMKV: einfachste Abdeckung, aber Shareware-Zwang und kein Lernen über
  die eigene Pipeline. Wird deshalb optional, nicht exklusiv.
- BD-J nachbauen: Java-Laufzeit + libbluray-BDJ ist schwergewichtig; für
  Playlist-Wahl reichen Heuristik und Handauswahl.

## 6b. UHD-Blu-ray (experimentell)

UHD bleibt eine eigene, ausdrücklich experimentelle Stufe. Maßgeblich ist die
AACS-Generation, die die Disc selbst nennt (`is_uhd`, `mkb_header`,
`content_cert_generation`):

- `AACS/MKB_RO.inf` beginnt mit dem Type-and-Version-Record (`10 00 00 0C`,
  MKB-Typ ab Byte 4, Version ab Byte 8, wie in libaacs `mkb.c`). MKB-Typ
  `0x48141003`/`0x48151003` heißt AACS 2.x und damit UHD, jeder andere Typ
  AACS 1 und damit normale Blu-ray.
- Fehlt ein solcher MKB-Kopf, entscheidet das erste Byte von
  `AACS/Content000.cer`: `0x00` = AACS 1, `0x10` = AACS 2.
- Nur wenn beides nichts Eindeutiges sagt, greifen die groben Marker: eine
  vorhandene `Content000.cer`, ein nichtleeres `Unit_Key_RO.inf` mit
  64-Byte-Sätzen oder eine MKB-Generation ab `0x40`. Ein genulltes
  Schlüsselfile allein genügt nicht.

Die groben Marker allein reichen nicht: jede AACS-Disc trägt eine
`Content000.cer`, und normale Blu-rays erreichen MKB-Versionen weit über
`0x40` (in der KEYDB z. B. „MKBv68“). Ohne die Generationsprüfung würde jede
gekaufte Blu-ray als UHD gelten und mit `BlurayProtected(BusEncryption)`
abgelehnt.

UHD-Fakten (`aacsVersion`, `busEncryptionRisk`, `unitKeysKnown`,
LibreDrive-Zustand, HDR) stehen in der Analyse, die Stufe heißt dann `uhd`. Der
Unit Key wird in derselben KEYDB gesucht, die auch libaacs benutzt: Pfad aus
den Einstellungen, sonst `%APPDATA%\aacs`, sonst `%ProgramData%\aacs`
(`uhd::inspect_resolved`).

- **Nur zwei Wege gelten als gangbar:** LibreDrive-Laufwerk (MakeMKV schaltet
  Bus Encryption ab) oder ein Unit Key für die Disc in der KEYDB. Fehlt beides,
  endet die Analyse mit `BlurayProtected(BusEncryption)` statt mit Datenmüll.
  `auto` nutzt bei UHD MakeMKV, sobald es installiert ist, und nur sonst den
  freien Weg mit Unit Keys. ISO bleibt bei libbluray; MakeMKV öffnet keine
  Images.
- **Bus Encryption** liefert ohne Read Data Key verschlüsselte Sektoren. Das
  RDK-Caching in KEYDB/libaacs ist ein Glücksfall, kein Plan. LibreDrive umgeht
  das Problem. Viele Laufwerke brauchen dafür einen Firmware-Flash (etwa MT1959
  auf BU40N 1.03MK) und `SDF.bin`-Mikrocode; das ist Nutzerarbeit.
- **AACS v82** (seit 2025) kann je nach MakeMKV-/libaacs-Version scheitern. Die
  Analyse warnt gesondert, statt in einen Hänger zu laufen.
- **HDR:** Remux ist der Standard und erhält HDR10, HDR10+-Metadaten und die
  Dolby-Vision-RPU. Eine Neukodierung setzt `p010le`, `main10` und
  BT.2020/smpte2084, kann dynamisches HDR aber verlieren; die Warnung nennt
  Dolby Vision bzw. HDR10+ beim Namen.
- **Speicherplatz:** UHD-Titel sind 66–100 GB groß. Der Remux schätzt 2,2-fach
  und die Warteschlange prüft vor dem Start `check_space`; zu wenig Platz endet
  mit klarer Zahl vor dem Rippen.

Grenzen: Ohne öffentliches AACS2-Host-Zertifikat hilft die VID kaum. UHD ohne
LibreDrive und ohne Unit Key ist ehrlich abgelehnt, nicht „vielleicht lesbar“.

## 6c. Laufende Hintergrund-Entschlüsseler

AnyDVD HD, DVDFab Passkey, Xreveal und DVDFab werden nur erkannt, nie gestartet
oder mitgeliefert. `drives::running_decrypters` liest `tasklist /fo csv /nh` und
matcht die Prozessnamen unabhängig von der Schreibweise; Fehler ergeben eine
leere Liste. Die Statuskarte zeigt aktive Programme, `disc.inf` der letzten Disc
und den Hinweis, dass der eigene Weg zuerst gilt.

Ist ein Entschlüsseler aktiv, kann die Analyse nach `MissingKey` transparent
lesen: Sie probt das erste Segment der Playlist direkt (`.m2ts`, ohne
`bluray:`) und baut bei Erfolg `TitleInput::BluraySegments`. Alle Segmente
müssen lesbar sein, sonst entfällt der Titel; ein einziges defektes Segment
verwirft den Rückfall. Kapitelmarken entfallen dabei (Warnung), die Laufzeit
bleibt; die Titeltabelle kennzeichnet solche Zeilen mit „Transparent“. Export
und Warteschlange übernehmen die gespeicherten Segmente.

Grenzen: `|` in Dateinamen gibt es auf Windows nicht, der concat-Protokollpfad
bleibt der Normalfall; für Sonderfälle schreibt Plattenbau eine Listendatei
neben das erste Segment und nutzt `-f concat -safe 0 -i`. Bus Encryption bei
UHD löst der transparente Weg nicht, und ohne erkannten Prozess bleibt alles
wie bisher. Wer den Entschlüsseler beendet, bekommt wieder die normale Meldung.

## 7. Stufenplan

| Task | Inhalt                                                   | Ergebnis                                          |
| ---- | -------------------------------------------------------- | ------------------------------------------------- |
| 20   | Erkennung, Disc-Merkmale, Fähigkeitsmodell, KEYDB-Parser | ehrlicher Status, Blu-ray wird als Quelle erkannt |
| 21   | MPLS-Playlists lesen, Titelmodell                        | Analyse ohne Schlüssel                            |
| 22   | libaacs/libbdplus/KEYDB beschaffen und einrichten        | entschlüsselungsbereit                            |
| 23   | AACS in Analyse/Export, Fehlerbilder                     | AACS-Discs archivierbar                           |
| 24   | BD+ mit VM/Tabellen und Warnungen                        | BD+-Discs ohne Bildfehler                         |
| 25   | Playlist-Verschleierung erkennen/auflösen                | richtige Filmfassung                              |
| 26   | Oberfläche: Status, Playlist-Wahl, Warnungen             | bedienbar                                         |
| 27   | DVD-Strukturschutz (ARccOS/PuppetLock)                   | auch DVD-Härtetests                               |
| 28   | Prüfmatrix, Diagnose, Kurzhinweis                        | belegbare Abdeckung                               |
| 29   | MakeMKV optional als Backend                             | hohe Abdeckung ohne DLL-Zwang                     |
| 30   | UHD (AACS 2.x, Bus Encryption, HDR)                      | experimentelle UHD-Unterstützung                  |
| 31   | Erkennung laufender Hintergrund-Entschlüsseler           | sauberes Zusammenspiel                            |

Reihenfolge und Details stehen in `Roadmap/Tasks/Task_20.md` ff.

**Umsetzungsstand:** Task_20 erkennt Blu-rays (Ordner/ISO/Laufwerk) und liefert
den ehrlichen Fähigkeitsstatus samt KEYDB-Zusammenfassung; Task_21 liest die
Playlists (MPLS) und zeigt Titel mit Laufzeit, Kapiteln und Sprachen, noch ohne
Entschlüsselung; Task_22 legt libaacs/libbdplus neben die App und richtet
KEYDB-Abruf samt Sicherung ein; Task_23 prüft vor der Analyse den Schlüssel
(Disc-ID, KEYDB, libaacs), probt mit `bluray:` und `-playlist` und meldet fehlende
Schlüssel als `BlurayProtected` mit Handlungsweg statt als DVD-Fehler.

**Abbilder (ISO):** Ein Abbild lässt sich nicht wie ein Ordner lesen. Die
Analyse öffnet es einmal ohne `-playlist`, liest die Playlists aus FFmpegs
Auflistung (`source::parse_bluray_listing`) und prüft jede einzeln. Grenzen:
nur Playlists ab drei Minuten (so filtert libbluray), keine Disc-ID, keine
Kapitel und keine Sprachen. Scheitert schon das Öffnen, entscheidet FFmpegs
Meldung über den Grund (`libaacs can't decrypt` → Schlüssel fehlt,
`install and configure libaacs` → DLL fehlt, sonst `BlurayImage`).

**Kapitel und Sprachen:** Beim Ordner/Laufwerk bleiben die Kapitel der
Playlist nach dem Probe erhalten, und Spuren ohne Sprache bekommen die Sprache
aus der STN-Tabelle über ihre PID (`probe::stream_pids`, als Matroska-Code).
Die Laufzeit bleibt die gemessene. Beim Export gehen die Kapitel als
FFMETADATA-Datei `<ziel>.chapters.part` in FFmpeg (`-f ffmetadata -i …`,
`-map_chapters 1`), bei einem Teilbereich auf dessen Anfang verschoben und
auf dessen Länge gekürzt; die Eingabe steht vor `-t`, sonst würde `-t` die
Metadaten statt der Ausgabe begrenzen. Die Datei existiert nur während des
Laufs.

**Hintergrund-Entschlüsseler (Task_31):** `bluray::decrypter` erkennt AnyDVD,
Passkey, Xreveal und DVDFab über `tasklist`; `BlurayStatus.decrypters` und ein
Hinweis zeigen den Zustand, `DiscStatus.disc_inf` markiert eine fremde
`disc.inf`. Scheitert `bluray:` mit `MissingKey`, ein Entschlüsseler läuft und
das erste Segment ist direkt lesbar, baut die Analyse `BluraySegments` mit
`concat:` (bei `|` eine Listendatei) und liest ohne Kapitel (Warnung). Ein
fehlendes Segment verwirft den Titel, ein defektes den ganzen Rückfall.

**UHD (Task_30):** `bluray::uhd` erkennt UHD-Marker, liest AACS-Version und HDR
und liefert `UhdInfo`. `BlurayLevel::Uhd` erscheint nur mit LibreDrive oder
bekanntem Unit Key. Ohne beides bricht die Analyse mit `BusEncryption` ab;
`auto` nimmt bei UHD zuerst MakeMKV, ISO bleibt beim freien Weg. Encodes mit
HEVC bekommen `p010le`, `main10` und BT.2020/smpte2084, bei Dolby Vision und
HDR10+ warnt die Analyse. Der Remux rechnet mit 2,2-fachem UHD-Platz, damit
`check_space` vor dem Start greift.

Der Weg zum Schlüssel: `bluray::aacs::prepare` liest die Disc-Merkmale, bildet die
Disc-ID und sucht sie in der KEYDB. Nur `Unencrypted` und `KeyPresent` werden
geprobt; bei fehlender DLL, fehlender KEYDB oder fehlendem Eintrag endet die
Analyse mit `AacsUnavailable`, `NoKeydb` bzw. `MissingKey` samt Disc-ID und
Handlungsweg statt mit dem DVD-Fehler. Ein AACS-Fehler trotz Schlüssel
wird genau einmal wiederholt (häufig transient bei Laufwerken); danach steht der
Grund im Fehler. Export, Staging und Warteschlange übernehmen das Umfeld über
`Title`, damit `libaacs.dll` im FFmpeg-Ordner vor `System32` gefunden wird und
kein `DVDCSS_METHOD` gesetzt ist. Schlüssel selbst werden nie protokolliert, die
Disc-ID schon (sie ist kein Geheimnis).

**BD+ (Task_24):** `bluray::bdplus` erkennt `BDSVM/*.svm` nur bei nichtleeren
Dateien und bewertet das Material getrennt (`vm0` nur mit `BUDA.xml` plus
nichtleerer `.svm` bereit, `convtab/*.bin` gezählt). Fehlt libbdplus oder passendes
Material, bleibt AACS die Voraussetzung: ohne Schlüssel gewinnt immer `MissingKey`.
Mit Schlüssel und Standardeinstellung (`bluray_allow_bdplus_risk = true`) werden
die Titel gelesen und mit `bdplusRisk` plus Warnung markiert; ist der Schalter
aus, endet die Analyse mit `BdPlusMissing`. Vorhandene VM schlägt Tabellen. Das
Material wird nicht automatisch geladen, sondern mit `scripts/fetch-bdplus.ps1`
(-VmArchive/-TableArchive, optional SHA-256) nach `%APPDATA%\bdplus` gebracht;
`bluray_bdplus_state` und der Status zeigen den Zustand. `with_support` setzt
denselben `PATH` wie AACS. Ein scheinbar erfolgreicher Export ohne BD+-Material
kann Klötzchen liefern – die Warnung ist deshalb Pflicht.

**Verschleierung (Task_25):** `bluray::obfuscation` gruppiert Playlists mit
Laufzeit ±1 s und mindestens 50 % gegenseitiger Segmentüberlappung; ab fünf
Playlists gilt eine Gruppe als verdächtig. Quellen in dieser Reihenfolge:
manuelle Wahl (Override), `disc.inf` (`playlists=`), `PlayPL`-Befehle aus
`MovieObject.bdmv`, zuletzt eine Heuristik auf monotone Clip-Reihenfolge, wenige
Wiederholungen, viele unterschiedliche Clips und Audiospuren. Die Befehle
werden im echten HDMV-Aufbau gelesen (12 Byte je Befehl: Gruppe BRANCH,
Untergruppe PLAY, Option PlayPL/PlayPL_PI/PlayPL_PM, Playlist als
Immediate-Operand; wie libbluray `mobj_parse.c`). Ein Befehl zählt nur, wenn er
auf eine Playlist der verdächtigen Gruppe zeigt: Menücode startet auch Logos
und Trailer, das sagt nichts über die richtige Fassung. Eine einzelne Playlist
ist nie eine Gruppe. Bestätigte Quellen
markieren den Treffer `confirmed`, die Heuristik `suspected` **mit** Warnung
„bitte prüfen“; alle Alternativen bleiben sichtbar, aber abgewählt und
`alternative`. Overrides liegen als `{disc_id: playlist}` in
`%APPDATA%\bluray\playlists.json` (atomar, tolerantes Lesen, kaputte Datei →
leer plus Warnung) und werden über `bluray_set_playlist` gesetzt. Ohne Signal
und ohne verdächtige Gruppe bleibt die bisherige Auswahl unverändert.

## 8. Abdeckung, Grenzen, offene Punkte

- **Kein Blu-ray-Laufwerk im Entwicklungsrechner.** Automatische Tests decken
  Parser, Befehlsaufbau, Fehlerklassen und Fähigkeiten ab; echte Discs nur
  manuell über die Prüfprotokolle.
- **KEYDB-Abdeckung unbekannt.** Ältere und Nischen-Discs sind oft vorhanden,
  ganz neue können fehlen. Ohne VUK hilft nur ein ungesperrtes Host-Zertifikat
  und ein passendes Laufwerk – oder KEYDB nachziehen.
- **BD+-Material** ist separat zu beschaffen; die Lizenzlage ist unklar.
- **Playlist-Heuristik kann irren.** Deshalb immer Handauswahl und, wenn
  vorhanden, `disc.inf`.
- **UHD** braucht LibreDrive-fähige Laufwerke, teils Firmware-Flash
  (MT1959, z. B. BU40N 1.03MK, `SDF.bin`). AACS v82 ist nicht garantiert.
- **BD-J** wird nicht ausgeführt. Extras, die nur über Menüs erreichbar sind,
  erscheinen trotzdem als Playlists, sind aber ggf. schwer zuzuordnen.
- **Sehr große Titel** (25–100 GB) brauchen freien Arbeitsplatz und Geduld;
  verlustfreies Staging ist Pflicht, bevor komprimiert wird.
- **Kurz gesagt:** eigene Discs, legale Privatkopie, wie bei DVDFab & Co. Die
  App erklärt nur, wenn Schlüssel oder Material fehlen.

## 9. Quellen (Auswahl)

- libbluray: <https://code.videolan.org/videolan/libbluray> (MPLS/CLPI-Parser,
  `bluray.h`), FFmpeg-Protokolldoku `bluray`.
- libaacs: <https://code.videolan.org/videolan/libaacs>, KEYDB-Format in
  `KEYDB.cfg`, Disc-ID = SHA-1 über `AACS/Unit_Key_RO.inf`.
- libbdplus: <https://code.videolan.org/videolan/libbdplus>.
- Windows-Builds: <https://github.com/KnugiHK/libaacs-libbdplus-windows>
  (LGPL, statisch gelinkte Krypto-Abhängigkeiten).
- FindVUK-Online-Datenbank: <http://fvonline-db.bplaced.net/>.
- MakeMKV: <https://www.makemkv.com/> (Preis, EULA, `makemkvcon`, LibreDrive).
- Doom9-Thread „Blu-ray playback with libaacs & libbdplus“ (BD+-VM/Tabellen,
  Verzeichnisse, RDK-Caching).
- AnyDVD-`disc.inf`-Format (`[disc] playlists=…`), u. a. im DVDFab-/JRiver-Forum
  dokumentiert.
