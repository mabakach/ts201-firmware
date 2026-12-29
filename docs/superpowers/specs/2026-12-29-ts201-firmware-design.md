# Design: Neue Firmware für das QNAP TS-201

Stand: 2026-12-29. Status: freigegeben.

## Absicht

Für das TS-201 gibt es keine neuen Images von QNAP. Ziel ist eine eigene Firmware
mit aktueller Software, die sich über eine Weboberfläche konfigurieren lässt.

## Ziele

- Aktueller LTS-Kernel und aktuelles Userland, reproduzierbar aus diesem Repo gebaut.
- Dateiserver mit zwei Platten.
- Weboberfläche als normaler Weg zur Konfiguration.
- Jeder Schritt am Gerät ist rückgängig zu machen.

## Nicht-Ziele (Vorschlag)

- Nachbau der QNAP-Apps: Multimedia, BitTorrent, Druckserver, Webhosting, AFP.
- NFS: Dateifreigabe nur über SMB.
- Unterstützung anderer Modelle.
- Zugriff aus dem Internet. Das Gerät ist für das lokale Netz gedacht.

## Scheitern wäre

- Ein Gerät, das sich nicht mehr starten oder wiederherstellen lässt.
- Datenverlust auf den Platten ohne ausdrückliche Bestätigung.
- Eine Oberfläche, für deren Alltagsaufgaben man doch die Konsole braucht.

## Hardware

Werte aus Fremdquellen, am Gerät zu prüfen.

| Teil | Wert |
|---|---|
| CPU | Freescale MPC8241 oder MPC8245, 32-Bit PowerPC (603e-Kern), 266 MHz |
| RAM | 128 MB |
| Flash | 16 MB S29GL128N (am TS-101 beobachtet) |
| SATA | Silicon Image 3512 |
| LAN | Realtek RTL8169 |
| RTC | Seiko S35390A (I2C) |
| Konsole | Header JP2, 3,3 V TTL, 115200 Baud |
| Bootloader | QNAP U-Boot 1.1.2, ohne Netzwerkunterstützung |

Quellen: <https://wiki.netbsd.org/ports/sandpoint/instqnap/>,
<https://github.com/zakinko/qnap-ppc-qts>

## Ansätze

| Ansatz | Vorteil | Nachteil |
|---|---|---|
| A: Debian-Ports + Webmin | fertige Oberfläche | inoffizielle Ports, träge bei 266 MHz |
| B: OpenWrt + LuCI | schlank | eigenes Target nötig, NAS-Funktionen dünn |
| **C: Buildroot + eigene Oberfläche** | schlank, passgenau | viel eigener Code, Sicherheit und Updates liegen bei uns |

**Gewählt: C.**

### Ablage des Systems

| Ansatz | Vorteil | Nachteil |
|---|---|---|
| **A: System im Flash, Platten nur für Daten** | Oberfläche läuft auch mit leeren oder defekten Platten; Platten dort einstellbar | QNAP-System wird überschrieben (vorher gesichert); 12 MB Platz |
| B: System auf den Platten, nur Kernel im Flash | viel Platz | Ersteinrichtung nicht in der Oberfläche |

**Gewählt: A.**

## Aufbau (Vorschläge)

- **Build:** Buildroot (aktuelles LTS) als `BR2_EXTERNAL`-Baum in diesem Repo.
  Gebaut wird in einem Linux-Container auf dem Mac.
- **Kernel:** aktueller LTS, Ausgangspunkt Plattform `linkstation`, eigener
  Device Tree für TS-201. Der TS-101 Device Tree aus `qnap-ppc-qts` dient als
  Vorlage (Lizenz vor Übernahme prüfen).
- **Flash:** U-Boot und seine Umgebung bleiben unverändert. Unser Kernel und das
  System (read-only SquashFS) liegen im Flash:

  | Bereich | Adresse ab Flash-Beginn | Grösse |
  |---|---|---|
  | Kernel | `0x000000` | 2 MB |
  | System | `0x200000` | 12 MB (bisher RootFS1 und RootFS2) |
  | Vendor (unberührt) | `0xe00000` | 1 MB |
  | U-Boot, U-Boot-Umgebung (unberührt) | `0xf00000` | 384 KB |
  | Konfiguration (JFFS2) | `0xf60000` | 640 KB |

  Die Aufteilung stammt aus einer Fremdquelle und wird am Gerät geprüft.
- **Platten:** nur Daten. RAID 1, RAID 0 oder Einzelplatten, in der Oberfläche
  wählbar. ext4; RAID mit `mdadm`.
- **Dienste:** SMB über `ksmbd` (braucht weniger RAM als Samba), SSH.
- **Weboberfläche:** ein kleiner Dienst in Rust mit serverseitig erzeugtem HTML.
  Davor `lighttpd` für HTTPS. Go scheidet aus, weil es 32-Bit PowerPC nicht
  unterstützt.
- **Konfiguration:** eine zentrale Datei im Konfigurationsbereich des Flash. Der
  Dienst erzeugt daraus die Konfigurationen der Systemdienste.

### Funktionen der Oberfläche, erste Version

- Anmeldung mit Administratorkonto, Passwort beim ersten Start setzen.
- Benutzer anlegen, ändern, löschen.
- Freigaben mit Rechten pro Benutzer (SMB).
- Platten einrichten (RAID 1, RAID 0, Einzelplatten), Platte tauschen und
  Verbund wiederherstellen, Volume löschen. Löschen nur mit ausdrücklicher Bestätigung.
- Status von RAID, Platten (SMART) und Speicherplatz.
- Netzwerk (DHCP oder feste Adresse, Rückfalladresse), Hostname, Zeit.
- SSH ein- und ausschalten, öffentliche Schlüssel hinterlegen (Anmeldung nur mit Schlüssel).
- Neustart und Herunterfahren.

### Netzwerk

- Vorgabe: DHCP. Kommt keine Adresse zustande, gilt die Rückfalladresse
  `192.168.1.50/24`, Gateway `192.168.1.1`, DNS `192.168.1.1 9.9.9.9`. DHCP wird
  weiter versucht; eine spätere Zusage ersetzt die Rückfalladresse.
- Adresse, Gateway und DNS des Rückfalls sind beim Image-Build einstellbar
  (`local/network.conf`, nicht im Git). Die genannten Werte sind die Vorgabe.
- Vorgabe für den Hostnamen: `ts201`.
- Das Gerät meldet sich per mDNS als `<hostname>.local` mit seinen Diensten
  (SMB, HTTPS, SSH).
- IP-Einstellungen und Hostname sind in der Oberfläche änderbar. Wird eine
  Änderung nicht bestätigt, gilt wieder die vorige.

Später: Firmware-Update über die Oberfläche, E-Mail-Alarm, USB-Kopiertaste,
Platten-Standby.

## Etappen

1. Repo, Build-Umgebung, Cross-Toolchain, Userland-Test in QEMU
   (QEMU bildet das TS-201 nicht nach).
2. Serielle Konsole anschliessen, U-Boot-Umgebung und Flash-Aufteilung notieren.
3. Kernel mit initramfs per `loadb` ins RAM laden und starten. Flash bleibt
   unberührt.
4. Aus diesem System das komplette Flash sichern und die Sicherung prüfen.
5. Treiber: SATA, LAN, RTC, LEDs, Tasten, Lüfter, Summer.
6. System als Flash-Abbild, Plattenverwaltung, Dienste.
7. Weboberfläche. Kann ab Etappe 1 parallel in QEMU entstehen.
8. Kernel und System ins Flash schreiben. Nach geprüfter Sicherung, beschriebenem
   Rückweg und mit Bestätigung; kann vor Etappe 7 geschehen.

## Risiken

- **Kernelgrösse:** QNAPs U-Boot startet laut `qnap-ppc-qts` nur 2 MB (dort für
  TS-101). Ein aktueller Kernel kann grösser sein. Dann braucht es ein
  angepasstes `bootcmd` oder einen Zwischenlader. Klärung in Etappe 2.
- **Systemgrösse:** 12 MB. Der Stand aus Etappe 1 ist komprimiert etwa 9 MB.
  Der Build bricht über der Grenze ab.
- **Treiber für Tasten, LEDs, Lüfter:** laufen vermutlich über einen
  Mikrocontroller. Protokoll aus NetBSD (`satmgr`) ableiten.
- **RAM:** 128 MB. Jeder neue Dienst wird am Verbrauch gemessen.

## Offen für die Umsetzung

Versionsnummern, Partitionsgrössen, Web-Framework, Seitenaufbau.

## Daten auf den Platten

Auf den Platten liegen Daten. Der Besitzer sichert vor dem ersten Versuch am
Gerät selbst, was bleiben soll. Eine Datenübernahme ist nicht Teil der Firmware;
die Platten dürfen bei der Einrichtung neu formatiert werden, nach ausdrücklicher
Bestätigung. Fremde Verbunde und Dateisysteme werden nie automatisch eingehängt.
