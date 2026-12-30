# Handbuch TS-201 Firmware

Neue, inoffizielle Firmware für das NAS QNAP TS-201, gebaut mit Buildroot. Das Projekt steht in keiner Verbindung zu QNAP.

> **Noch nie auf einem Gerät gelaufen.** Alles, was hier als geprüft gilt, ist in QEMU geprüft. QEMU bildet das TS-201 nicht nach.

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
| Kernel und Device Tree für das TS-201 | gebaut, am Gerät ungeprüft |
| [Flash sichern](Installation.md#flash-sichern) | mit nachgestelltem Gerät geprüft, am Gerät ungeprüft |
| Ins Flash schreiben | offen, noch keine Skripte |

## Gerät

| Teil | Wert (aus Fremdquellen, am Gerät zu prüfen) |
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
