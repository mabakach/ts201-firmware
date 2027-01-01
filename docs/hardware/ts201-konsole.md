# TS-201: Konsole und Bestandsaufnahme

Stand 30.12.2026, am Gerät ausgelesen. Protokoll: [console-log.md](console-log.md). Anschluss: [Serielle Konsole](../handbuch/Serielle-Konsole.md).

## Gerät

| | Wert |
|---|---|
| Board | 20004-000124-RS V200 (JP2 als Buchsenleiste) |
| CPU | MPC8245 Rev. 1.4, 266,666 MHz, Bus 133,333 MHz |
| RAM | 128 MB ab `0x00000000` |
| Flash | S29GL128N, 16 MB ab `0xff000000`, 128 Sektoren zu 128 KB |
| U-Boot | 1.1.2 (Aug 28 2005), ohne Netzwerk (`No ethernet found`) |
| QNAP-Kernel | 2.6.12.3, 1964631 Byte, Prüfsumme in Ordnung |

## U-Boot-Umgebung

    baudrate=115200
    bootcmd=bootm ff000000 ff200000
    bootdelay=1
    bootargs=console=ttyS0,115200n8 root=/dev/ram

`bdinfo` meldet `ethaddr = 00:00:00:00:00:00`.

## Befehle

Vorhanden sind unter anderem `loadb`, `bootm`, `iminfo`, `crc32`, `protect`, `erase`, `cp`, `cmp` und `saveenv`.

## Flash-Aufteilung laut QNAP-Kernel

| Bereich | Name |
|---|---|
| `0x000000`–`0x200000` | Kernel |
| `0x200000`–`0x500000` | RootFS1 |
| `0x500000`–`0xe00000` | RootFS2 |
| `0xe00000`–`0xf00000` | Vendor |
| `0xf00000`–`0xf40000` | U-Boot |
| `0xf40000`–`0xf60000` | U-Boot Config |
| `0xf60000`–`0x1000000` | NAS Config |

`flinfo` zeigt die Sektoren `0xfff00000`, `0xfff20000` und `0xfff40000` als schreibgeschützt (`RO`).

## Vergleich mit den Annahmen des Device Tree

Flash-Basis, Flash-Grösse, U-Boot-Adresse, RAM-Grösse und Aufteilung stimmen überein.

## Offen vor dem Schreiben ins Flash

`bootcmd` lädt neben dem Kernel ein Ramdisk-Abbild ab `0xff200000`. Dort soll künftig das SquashFS liegen, das kein Ramdisk-uImage ist. `bootcmd` muss dafür auf `bootm ff000000` geändert werden (`saveenv`), oder es braucht eine andere Lösung. Das betrifft Aufgabe 6 des [Inbetriebnahme-Plans](../superpowers/plans/2026-12-29-hardware-bringup.md).

Erledigt am 31.12.2026: `bootcmd` ist `bootm ff000000`.

## U-Boot darf das Abbild nicht entpacken

Am 30.12.2026 scheiterten die ersten Starts: Der Startcode meldete beim Entpacken des Kernels `XZ-compressed data is corrupt`, mit gzip `uncompression error`. Eine Prüfsumme im Startcode zeigte, dass die Daten im RAM schon vorher nicht mehr dem Abbild entsprachen, obwohl U-Boot die Übertragung als richtig geprüft hatte. Ohne äussere Kompression (U-Boot kopiert nur) stimmt die Prüfsumme und Linux startet. Warum U-Boots Entpacken die Daten beschädigt, ist nicht geklärt.

Das Abbild ist deshalb ein unkomprimiertes uImage mit XZ-komprimiertem Kernel darin. Das gilt auch für den Kernel, der später ins Flash kommt.

## Sicherung des Flash

Am 30.12.2026 gesichert und geprüft (16 MB). Die Prüfsummen von QNAP-Kernel und -Ramdisk in der Sicherung stimmen. Die Sicherung liegt nicht im Repository.

## Am laufenden System beobachtet

- RTL8169 mit 1 Gbit/s, Adresse per DHCP (erst nach dem ersten Versuch).
- MAC-Adresse beginnt mit `00:e0:4c` und ist nicht die vom Aufkleber. Offen.
- Uhr-Chip erkannt, Zeit beim Start nicht lesbar. Offen.
- SATA-Chip erkannt, ohne Platten geprüft.
