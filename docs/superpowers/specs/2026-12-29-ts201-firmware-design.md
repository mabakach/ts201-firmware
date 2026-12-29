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

## Aufbau (Vorschläge)

- **Build:** Buildroot (aktuelles LTS) als `BR2_EXTERNAL`-Baum in diesem Repo.
  Gebaut wird in einem Linux-Container auf dem Mac.
- **Kernel:** aktueller LTS, Ausgangspunkt Plattform `linkstation`, eigener
  Device Tree für TS-201. Der TS-101 Device Tree aus `qnap-ppc-qts` dient als
  Vorlage (Lizenz vor Übernahme prüfen).
- **Flash:** U-Boot bleibt unverändert. Ins Flash kommt nur der Kernel.
- **Platten:** RAID 1 mit `mdadm`. Systempartition (read-only SquashFS),
  Konfigurationspartition und Datenpartition, jeweils gespiegelt.
- **Dienste:** SMB über `ksmbd` (braucht weniger RAM als Samba), NFS, SSH.
- **Weboberfläche:** ein kleiner Dienst in Rust mit serverseitig erzeugtem HTML.
  Davor `lighttpd` für HTTPS. Go scheidet aus, weil es 32-Bit PowerPC nicht
  unterstützt.
- **Konfiguration:** eine zentrale Datei auf der Konfigurationspartition. Der
  Dienst erzeugt daraus die Konfigurationen der Systemdienste.

### Funktionen der Oberfläche, erste Version

- Anmeldung mit Administratorkonto, Passwort beim ersten Start setzen.
- Benutzer anlegen, ändern, löschen.
- Freigaben mit Rechten pro Benutzer (SMB, NFS).
- Status von RAID, Platten (SMART) und Speicherplatz.
- Netzwerk (DHCP oder feste Adresse), Hostname, Zeit.
- SSH ein- und ausschalten, öffentliche Schlüssel hinterlegen (Anmeldung nur mit Schlüssel).
- Neustart und Herunterfahren.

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
6. System auf den Platten, Dienste.
7. Weboberfläche. Kann ab Etappe 1 parallel in QEMU entstehen.
8. Kernel ins Flash schreiben. Erst nach geprüfter Sicherung und mit Bestätigung.

## Risiken

- **Kernelgrösse:** QNAPs U-Boot startet laut `qnap-ppc-qts` nur 2 MB (dort für
  TS-101). Ein aktueller Kernel kann grösser sein. Dann braucht es ein
  angepasstes `bootcmd` oder einen Zwischenlader. Klärung in Etappe 2.
- **Treiber für Tasten, LEDs, Lüfter:** laufen vermutlich über einen
  Mikrocontroller. Protokoll aus NetBSD (`satmgr`) ableiten.
- **RAM:** 128 MB. Jeder neue Dienst wird am Verbrauch gemessen.

## Offen für die Umsetzung

Versionsnummern, Partitionsgrössen, Web-Framework, Seitenaufbau.

## Daten auf den Platten

Auf den Platten liegen Daten. Der Besitzer sichert vor dem ersten Versuch am
Gerät selbst, was bleiben soll. Eine Datenübernahme ist nicht Teil der Firmware;
die Platten dürfen bei der Einrichtung neu formatiert werden, nach ausdrücklicher
Bestätigung.
