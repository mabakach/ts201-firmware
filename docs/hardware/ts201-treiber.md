# TS-201: Treiber am Gerät

Stand 30.12.2026, geprüft mit dem RAM-System (Linux 6.18.71).

## Gerätenamen

| Funktion | Name |
|---|---|
| Netzwerk | `eth0` (RTL8169sc) |
| Uhr | `/dev/rtc0` (S-35390A, I2C-Bus 0, Adressen `0x30`–`0x37`) |
| Konsole | `/dev/ttyS0`, 115200 Baud |
| Mikrocontroller (PIC) | `/dev/ttyS1`, 19200 Baud, 8N1 |
| Flash | `/dev/mtd0` bis `mtd5` |

## Mikrocontroller

Er hängt am zweiten UART des MPC8245. U-Boot lässt diesen ausgeschaltet; ohne das Bit im DUART-Register (`0xfc004511`) kommt kein Zeichen an, und `reboot` und `poweroff` wirken nicht. Der Board-Code schaltet ihn beim Start ein.

**Vor dem ersten Zeichen immer 19200 Baud einstellen und die Schnittstelle dabei offen halten:**

    exec 3<>/dev/ttyS1
    stty raw -echo 19200 <&3
    printf P >&3

Nach dem Start steht die Schnittstelle auf 9600 Baud. Am 30.12.2026 wurde das Gerät neu gestartet, kurz nachdem ein Zeichen ohne diese Einstellung gesendet worden war. Vermutlich hat der Mikrocontroller es als Reset-Befehl gelesen; bewiesen ist das nicht.

### Befehle

| Zeichen | Wirkung | Stand |
|---|---|---|
| `P` | Piepton | geprüft |
| `V` | Status-LED grün | geprüft |
| `W` | Status-LED rot | aus NetBSD, ungeprüft |
| `f` | Neustart | `reboot` geprüft |
| `A` | Ausschalten | aus NetBSD, ungeprüft |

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

## Offen

- `poweroff`
- Uhrzeit nach einem Stromausfall
- SATA mit zwei leeren Platten
- Lüfter: ob der Mikrocontroller ihn selbst regelt, Befehle

## Hilfsprogramm

`ts201-pic beep|led-green|led-red` ist im System für das Flash enthalten. Beim Start wird die Status-LED grün; meldet `mdadm` ein beschädigtes RAID, wird sie rot, nach abgeschlossener Wiederherstellung wieder grün. `led-red` und das Verhalten beim RAID-Fehler sind am Gerät noch ungeprüft.

SATA wird erst mit dem System im Flash geprüft: Solange das serielle Kabel steckt, lassen sich keine Platten einbauen.
