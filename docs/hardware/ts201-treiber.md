# TS-201: Treiber am Gerät

Stand 01.01.2027, geprüft mit dem RAM-System und dem System im Flash (Linux 6.18.71).

## Gerätenamen

| Funktion | Name |
|---|---|
| Netzwerk | `eth0` (RTL8169sc) |
| Uhr | `/dev/rtc0` (S-35390A, I2C-Bus 0, Adressen `0x30`–`0x37`) |
| Konsole | `/dev/ttyS0`, 115200 Baud |
| Mikrocontroller (PIC) | `/dev/ttyS1`, 19200 Baud, 8N1 |
| Flash | `/dev/mtd0` bis `mtd5` |

## LEDs am Netzwerkanschluss

Orange leuchtet bei Link, Grün blinkt bei Datenverkehr. Dafür braucht der RTL8110SC den LED-Modus 01 (`Config1`, Bits 7:6). Nach dem Einschalten steht er auf 11, dann zeigen die LEDs nichts Brauchbares. QNAPs Treiber `r1000.ko` schreibt `0x40` nach `Config1`; hier setzt `0002-r8169-set-the-port-LEDs-of-the-QNAP-TS-201.patch` nur die beiden LED-Bits, nur auf diesem Board.

## Mikrocontroller

Er hängt am zweiten UART des MPC8245. U-Boot lässt diesen ausgeschaltet; ohne das Bit im DUART-Register (`0xfc004511`) kommt kein Zeichen an, und `reboot` und `poweroff` wirken nicht. Der Board-Code schaltet ihn beim Start ein.

**`/dev/ttyS1` nie öffnen.** Am 31.12.2026 startete das Gerät schon beim Öffnen der Schnittstelle neu, ohne Meldung, auch mit sofort folgendem `stty 19200 raw -echo`. Die Ursache ist unbekannt. Deshalb werden die Register des UART direkt geschrieben, wie es der Kernel bei Neustart und Ausschalten tut (19200 8N1, Teiler 434, Basis `0xfc004600`):

    devmem 0xfc004603 8 0x83
    devmem 0xfc004600 8 0xb2
    devmem 0xfc004601 8 0x01
    devmem 0xfc004603 8 0x03
    devmem 0xfc004600 8 0x50

Meldungen des Mikrocontrollers (Tasten) lassen sich damit noch nicht sicher empfangen.

### Befehle

| Zeichen | Wirkung | Stand |
|---|---|---|
| `P` | Piepton | geprüft |
| `V` | Status-LED grün | geprüft |
| `W` | Status-LED rot | aus NetBSD, ungeprüft |
| `f` | Neustart | `reboot` geprüft |
| `A` | Ausschalten | `poweroff` geprüft |

### Meldungen

| Zeichen | Bedeutung |
|---|---|
| `h` | USB-Copy-Taste |
| `j` | Reset-Taste |
| `@` | Ein-Taste, lang gedrückt |
| `s`, `q` | kommen wiederholt, Bedeutung unbekannt |

Quelle: NetBSD `sys/arch/sandpoint` (`satmgr.c`, `altboot/brdsetup.c`).

## Ergebnisse

| Prüfung | Ergebnis |
|---|---|
| LAN | 1000 Mbit/s Full, je 100 MB in beide Richtungen ohne Fehler (2,3 und 3,1 MB/s über SSH) |
| Uhr | stellen und lesen geht |
| Temperatur | kein Sensor am I2C-Bus gefunden |
| `reboot` | landet in U-Boot |
| Tasten | alle drei melden sich |
| SMB | Datei auf das Volume kopiert und wieder geöffnet |
| SATA | zwei Platten mit je 750 GB erkannt, SMART lesbar, fremde Daten bleiben unberührt |
| RAID 1 | angelegt über die Weboberfläche; der erste Abgleich läuft mit rund 30 MB/s (750 GB: etwa 7 Stunden) |

## Offen

- Uhrzeit nach einem Stromausfall
- Lüfter: ob der Mikrocontroller ihn selbst regelt, Befehle

## Hilfsprogramm

`ts201-pic beep|led-green|led-red` ist im System für das Flash enthalten und arbeitet mit `devmem`. Beim Start wird die Status-LED grün; meldet `mdadm` ein beschädigtes RAID, wird sie rot, nach abgeschlossener Wiederherstellung wieder grün. `led-red` und das Verhalten beim RAID-Fehler sind am Gerät noch ungeprüft.

Solange das serielle Kabel steckt, lassen sich keine Platten einbauen.
