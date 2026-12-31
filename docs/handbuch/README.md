# Handbuch TS-201 Firmware

Neue, inoffizielle Firmware für das NAS QNAP TS-201, gebaut mit Buildroot. Das Projekt steht in keiner Verbindung zu QNAP.

> **Seit dem 31.12.2026 auf einem Gerät (Board V200) installiert.** Die Rückkehr zu QNAP ist noch ungeprüft. Wo „in QEMU geprüft“ steht, ist nur das gemeint; QEMU bildet das TS-201 nicht nach.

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

| Funktion | Stand |
|---|---|
| System aus nur lesbarem SquashFS, Einstellungen in `/config` | in QEMU geprüft |
| Platten: RAID 1, RAID 0, einzeln, Platte ersetzen | in QEMU geprüft |
| SMB-Freigaben mit Benutzern (`ksmbd`) | in QEMU geprüft |
| SSH nur mit Schlüssel | in QEMU geprüft |
| Überwachung der Platten, Speicherbedarf unter Last | in QEMU geprüft |
| Weboberfläche (HTTPS): Netz, Benutzer, Freigaben, Platten, System | in QEMU geprüft |
| DHCP mit Rückfalladresse, mDNS | in QEMU geprüft |
| Start aus dem Flash, Netz (DHCP), mDNS | am Gerät geprüft |
| Weboberfläche: Ersteinrichtung, Passwort bleibt nach Neustart | am Gerät geprüft |
| Status-LED, Neustart und Ausschalten über den Mikrocontroller | am Gerät geprüft |
| [Flash sichern](Installation.md#flash-sichern) und [ins Flash schreiben](Installation.md#ins-flash-schreiben) | am Gerät geprüft |
| Platten erkennen, SMART lesen, RAID 1 anlegen | am Gerät geprüft |
| SSH mit hinterlegtem Schlüssel | am Gerät geprüft |
| SMB-Freigabe: Datei kopieren und wieder öffnen | am Gerät geprüft |
| [Update über die Weboberfläche](Bedienung.md#aktualisieren) | in QEMU geprüft |
| Zurück zu QNAP | am Gerät ungeprüft |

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
