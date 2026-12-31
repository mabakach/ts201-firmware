# Update über die Weboberfläche

Stand: 31.12.2026, Entwurf.

## Absicht

Eine neue Version der Firmware wird als Datei in der Weboberfläche hochgeladen und vom Gerät selbst ins Flash geschrieben. Die nächste Installation über das serielle Kabel soll die letzte sein.

## Ziele

- Kernel und System mit einer Datei aktualisieren.
- Einstellungen, Schlüssel und Passwörter (`/config`) sowie die Daten auf den Platten bleiben.
- Eine falsche, unvollständige oder beschädigte Datei wird abgelehnt, bevor etwas geschrieben wird.

## Keine Ziele

- Herunterladen von Releases durch das Gerät (kann später aufsetzen).
- Signierte Pakete: wer als Administrator hochladen darf, kontrolliert das Gerät ohnehin.
- Aktualisieren von U-Boot, U-Boot-Umgebung oder Vendor-Bereich. Diese werden nie geschrieben.

## Nicht erreichbar

Das Kabel kann nicht ganz ausgeschlossen werden. Im Flash ist kein Platz für eine zweite Kopie oder ein Rettungssystem, und U-Boot hat kein Netzwerk. Ein Stromausfall während des Schreibens oder ein fehlerhaftes neues Image macht das Kabel wieder nötig. Die Oberfläche sagt das vor dem Schreiben.

## Ansätze

- **A, Datei hochladen (gewählt):** kommt ohne Internet und ohne öffentliches Repo aus.
- **B, Gerät holt das Release von GitHub:** bequemer, braucht aber ein öffentliches Repo, Signaturen und Internet am NAS.

## Ablauf aus Sicht des Benutzers

1. Seite „System“, Abschnitt „Aktualisieren“: Datei wählen, hochladen.
2. Das Gerät prüft die Datei und zeigt die installierte und die neue Version mit Baudatum. Eine ältere Version ist erlaubt.
3. Bestätigen. Die Seite meldet: nicht ausschalten, nach einigen Minuten neu laden.
4. Die Status-LED ist während des Schreibens rot, nach dem Neustart grün. Die Seite „Info“ zeigt die neue Version.

## Das Paket

`ts201-<Version>.update`, vom Build des Geräte-Images erzeugt: ein Textkopf (Formatkennung, Gerätetyp, Version, Baudatum, je Teil Länge und SHA-256), danach Kernel und System.

## Prüfungen

Vor der Anzeige in Schritt 2: Formatkennung, Gerätetyp, Dateilänge, SHA-256 beider Teile, Kennung des Kernels (uImage) und des Systems (SquashFS), Grösse passend zu den Partitionen.

Vor dem Schreiben: das System läuft aus dem Flash (nicht als RAM-Start), die Partitionen heissen und sind so gross wie erwartet, kein Vorgang auf den Platten läuft, keine Netzänderung wartet auf Bestätigung.

## Schreiben

- Das System läuft aus der Partition, die überschrieben wird. Der Schreibvorgang läuft deshalb vollständig aus dem RAM: eigener Prozess, im Speicher festgehalten, alle anderen Prozesse vorher angehalten (nicht beendet). Er startet keine Programme aus dem System mehr.
- Erst System, dann Kernel. Sektoren mit gleichem Inhalt werden übersprungen.
- Jeder geschriebene Sektor wird zurückgelesen. Bei einer Abweichung bis zu drei Versuche.
- Gelingt es: Neustart direkt aus dem Prozess. Gelingt es nicht: kein Neustart, LED bleibt rot, Meldung auf der seriellen Konsole.

## Hochladen

- Die Grenze für Anfragen (64 KiB) wird nur für die Upload-Adresse angehoben.
- Die Datei wird nach `/tmp` geschrieben, nicht als Ganzes in den Speicher gelesen.
- Ohne gültige Anmeldung und Formular-Token nimmt `ts201-web` nichts an. `lighttpd` puffert die Anfrage vorher in `/tmp`; bei höchstens 16 MiB ist das im Heimnetz hinnehmbar.
- Ein abgelehntes oder nicht bestätigtes Paket wird wieder gelöscht.

## Tests

- Paket erzeugen und prüfen: jede Prüfung oben hat einen Fall, der sie auslöst.
- In QEMU: Start vom System auf einem simulierten Flash (`block2mtd`), Update über HTTPS, Neustart, neue Version läuft, `/config` unverändert.
- Am Gerät, Kabel noch gesteckt und Platten ausgebaut: nach der Installation ein Update über die Oberfläche. Erst wenn das gelingt, kommt das Kabel weg.

## Offen für die Umsetzung

Genauer Aufbau des Textkopfs, Aufteilung im Code, Art des Flash-Zugriffs, Texte der Oberfläche.
