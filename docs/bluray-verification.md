# Blu-ray-Prüfmatrix

> Wann lesen: vor einer Freigabe von Blu-ray-/UHD-Funktionen und beim Ausfüllen
> eigener Prüfungen. Automatische Tests decken Parser, Befehle und Fehlerklassen
> ab, aber keine echten Discs.

Ohne Laufwerk auf dem Entwicklungsrechner ist diese Matrix der Beleg. Sie wird mit
eigenen Discs gefüllt und fortgeschrieben. Ehrlicher Maßstab: lieber eine Lücke
eintragen als „läuft“ behaupten.

## Gerät und Stand

| Feld                                   | Wert    |
| -------------------------------------- | ------- |
| Laufwerk (Modell, Firmware, Anschluss) | _offen_ |
| Windows-Version                        | _offen_ |
| Plattenbau-Version                     | _offen_ |
| FFmpeg-Version (`ffmpeg -version`)     | _offen_ |
| KEYDB-Stand (Datum, Alter)             | _offen_ |
| Marker MakeMKV (Pfad, Version, Lizenz) | _offen_ |
| Marker Hintergrund-Entschlüsseler      | _offen_ |
| BD+-VM/Tabellen vorhanden              | _offen_ |
| Datum der letzten Zeile                | _offen_ |

## Vorgehen je Disc

1. Disc einlegen, in Plattenbau analysieren, Titelzahl und Hauptfilm prüfen;
   benutzten Weg (frei oder MakeMKV) notieren.
2. Hauptfilm exportieren (verlustfrei), danach die **ersten zwei Minuten**
   sichten: Blocken, Sprünge, Tonversatz.
3. Laufzeit gegen die Hülle/Abspielprogramm vergleichen, Abweichung notieren.
4. Zeile ausfüllen. Fehlschläge mit der Meldung aus der App eintragen.
5. UHD zusätzlich: Weg (LibreDrive, Unit Key, abgelehnt), Bus-Encryption-
   Meldung, HDR-Format und Wiedergabe auf HDR-Gerät notieren. Ohne LibreDrive
   ist die Ablehnung mit `BusEncryption` ein gültiges Ergebnis.
6. Mit laufendem Entschlüsseler (Xreveal/Passkey): Disc ohne KEYDB einlegen,
   Hinweis und „Transparent lesen“ prüfen, Kapitel und Laufzeit beurteilen.
   Danach den Entschlüsseler beenden und erneut analysieren.

## Matrix (Mindestumfang 20, davon ≥ 3 BD+, ≥ 3 verschleiert)

| #   | Disc | Kategorie          | MKB | Disc-ID | BD+ | Verschleierung | Ergebnis (Titel/Export) | Bildprüfung 2 min | Laufzeitabweichung | Bemerkungen |
| --- | ---- | ------------------ | --- | ------- | --- | -------------- | ----------------------- | ----------------- | ------------------ | ----------- |
| 1   |      | AACS mit VUK       |     |         |     |                |                         |                   |                    |             |
| 2   |      | AACS mit VUK       |     |         |     |                |                         |                   |                    |             |
| 3   |      | AACS ohne VUK      |     |         |     |                |                         |                   |                    |             |
| 4   |      | AACS ohne VUK      |     |         |     |                |                         |                   |                    |             |
| 5   |      | BD+                |     |         |     |                |                         |                   |                    |             |
| 6   |      | BD+                |     |         |     |                |                         |                   |                    |             |
| 7   |      | BD+                |     |         |     |                |                         |                   |                    |             |
| 8   |      | verschleiert       |     |         |     |                |                         |                   |                    |             |
| 9   |      | verschleiert       |     |         |     |                |                         |                   |                    |             |
| 10  |      | verschleiert       |     |         |     |                |                         |                   |                    |             |
| 11  |      | Serie              |     |         |     |                |                         |                   |                    |             |
| 12  |      | Serie              |     |         |     |                |                         |                   |                    |             |
| 13  |      | Film               |     |         |     |                |                         |                   |                    |             |
| 14  |      | Film               |     |         |     |                |                         |                   |                    |             |
| 15  |      | UHD                |     |         |     |                |                         |                   |                    |             |
| 16  |      | UHD                |     |         |     |                |                         |                   |                    |             |
| 17  |      | unverschlüsselt    |     |         |     |                |                         |                   |                    |             |
| 18  |      | unverschlüsselt    |     |         |     |                |                         |                   |                    |             |
| 19  |      | DVD-Strukturschutz |     |         |     | –              |                         |                   |                    |             |
| 20  |      | DVD-Strukturschutz |     |         |     | –              |                         |                   |                    |             |

Kategorien wie „AACS ohne VUK“ oder „UHD“ dürfen ehrlich als Fehlschlag enden,
solange die Meldung verständlich ist.

## Abnahmekriterien

- Kein stiller Bildfehler: sichtbare Fehler stehen in der Zeile.
- Bekannte Schlüssel führen in **≥ 90 %** zu lesbaren Haupttiteln.
- Verschleierte Discs werden in **100 %** der Fälle manuell richtig gewählt.
- Jeder Fehlschlag nennt eine verständliche Meldung (Schlüssel, DLL, Material,
  Strukturschutz, Laufwerk).

## Supportbericht

- In der App: Einstellungen → Blu-ray → „Diagnose kopieren“ (standardmäßig
  anonymisiert). Zusätzlich liegt der Text unter `%APPDATA%\diagnostics.txt`.
- Ohne startende App:
  `powershell -ExecutionPolicy Bypass -File scripts\bluray-diagnostics.ps1`
  (anonymisiert; `-Unanonymisiert` für volle Pfade).
- Enthalten sind Versionen, DLL-Hashes, KEYDB-Zähler, Laufwerk, MKB, Disc-ID und
  BD+-Marker. Schlüssel sind nicht enthalten, Disc-IDs dürfen stehen bleiben.

## Nachtrag BDAV/AVCHD (Task_49)

| #   | Quelle                  | Kategorie          | Ergebnis | Bildprüfung 2 min | Bemerkungen |
| --- | ----------------------- | ------------------ | -------- | ----------------- | ----------- |
| 21  | AVCHD-DVD vom Camcorder | AVCHD, lange Clips |          |                   |             |
| 22  | BD-RE Aufnahme (BDAV)   | unverschlüsselt    |          |                   |             |
| 23  | BD-RE Aufnahme (BDAV)   | AACS-recordable    |          |                   |             |

## Nachtrag ISO-Export (Task_52)

| #   | Quelle                                  | Kategorie  | Ergebnis | Bildprüfung 2 min | Bemerkungen |
| --- | --------------------------------------- | ---------- | -------- | ----------------- | ----------- |
| 24  | MakeMKV-Backup einer Blu-ray → ISO      | ISO-Export |          |                   |             |
| 25  | ISO unter Windows mounten und abspielen | ISO-Export |          |                   |             |
