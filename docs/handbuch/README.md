# Handbuch TS-201 Firmware

Neue, inoffizielle Firmware für das NAS QNAP TS-201, gebaut mit Buildroot. Das Projekt steht in keiner Verbindung zu QNAP.

> **Seit dem 31.12.2026 auf einem Gerät (Board V200) installiert.** Die Rückkehr zu QNAP ist noch ungeprüft. Was nur in QEMU geprüft ist, kann am Gerät scheitern; QEMU bildet das TS-201 nicht nach.

## Seiten

- [Image bauen](Image-bauen.md)
- [Installation](Installation.md)
- [Serielle Konsole](Serielle-Konsole.md)
- [Bedienung](Bedienung.md)
- [Aufbau](Aufbau.md)
- [Tests](Tests.md)
- [Versionen und Aktualisieren](Versionen-und-Aktualisieren.md)
- [Fehlersuche](Fehlersuche.md)

## Stand

| Funktion | In QEMU | Am Gerät (Board V200) |
|---|---|---|
| Start aus dem Flash, System nur lesbar, Einstellungen in `/config` | geprüft | geprüft |
| DHCP | geprüft | geprüft |
| Rückfalladresse ohne DHCP | geprüft | ungeprüft |
| mDNS (`ts201.local`) | geprüft | geprüft |
| Weboberfläche über HTTPS, Ersteinrichtung mit Passwort | geprüft | geprüft |
| Feste Netzwerkadresse mit Bestätigung | geprüft | ungeprüft |
| Benutzer | geprüft | geprüft |
| Freigaben über SMB (`ksmbd`): Datei kopieren und wieder öffnen | geprüft | geprüft |
| SSH, nur mit Schlüssel | geprüft | geprüft |
| Platten erkennen, SMART lesen | geprüft | geprüft |
| RAID 1 anlegen | geprüft | geprüft |
| RAID 0, einzelne Platten, Platte ersetzen | geprüft | ungeprüft |
| Überwachung der Platten (`storage status`, Systemprotokoll, rote LED) | geprüft, ohne LED | ungeprüft |
| Status-LED grün, Neustart, Ausschalten | nicht nachgebildet | geprüft |
| Flash sichern und schreiben per Kabel | nicht nachgebildet | geprüft |
| [Update über die Weboberfläche](Bedienung.md#aktualisieren), auch mit eingehängtem RAID 1 | geprüft | geprüft |
| Zurück zu QNAP | nicht nachgebildet | ungeprüft |

## Gerät

| Teil | Wert (Board V200) |
|---|---|
| CPU | Freescale MPC8241/8245, 32-Bit PowerPC 603e, 266 MHz |
| RAM | 128 MB |
| Flash | 16 MB (S29GL128N) |
| SATA | Silicon Image 3512 |
| LAN | Realtek RTL8169 |
| Uhr | Seiko S35390A |
| Bootloader | QNAP U-Boot 1.1.2, ohne Netzwerk |

Quellen: [NetBSD-Wiki](https://wiki.netbsd.org/ports/sandpoint/instqnap/), [qnap-ppc-qts](https://github.com/zakinko/qnap-ppc-qts)

Lizenz: GPL-2.0-only.
