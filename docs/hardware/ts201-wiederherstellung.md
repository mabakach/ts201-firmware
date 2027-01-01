# TS-201: Flash schreiben und zurück zu QNAP

Alle Befehle laufen in U-Boot über die serielle Konsole. U-Boot (`0xfff00000` bis `0xfff3ffff`) wird **nie** geschrieben. Solange es unversehrt ist, lässt sich jeder andere Bereich erneut schreiben.

Voraussetzung ist eine geprüfte Sicherung (`scripts/backup-flash.sh`).

## Bereiche

| Bereich | Start | Ende | Länge | Datei der Sicherung | Unser System |
|---|---|---|---|---|---|
| Kernel | `ff000000` | `ff1fffff` | `200000` | `mtd0.bin` | `cuImage.ts201-nas` |
| System | `ff200000` | `ffdfffff` | `c00000` | `mtd1.bin` | `rootfs.squashfs` |
| Config | `fff60000` | `ffffffff` | `a0000` | `mtd5.bin` | gelöscht |

## Einen Bereich schreiben

1. Prüfsumme der Datei auf dem Mac berechnen und notieren:

       python3 -c 'import sys,zlib; d=open(sys.argv[1],"rb").read(); print(f"{len(d):x} {zlib.crc32(d):08x}")' DATEI

2. In U-Boot `loadb 2000000`, picocom beenden, übertragen:

       kermit + scripts/send-kernel.ksc /dev/cu.usbserial-XXXX DATEI

   Etwa 9 KB/s: 2 MB dauern 4 Minuten, 12 MB rund 23 Minuten.

3. Prüfsumme im RAM vergleichen. `LÄNGE` ist die erste Zahl aus Schritt 1. **Weichen die Summen ab, nicht weitermachen.**

       crc32 2000000 LÄNGE

4. Schreiben, mit `START` und `ENDE` aus der Tabelle:

       protect off START ENDE
       erase START ENDE
       cp.b 2000000 START LÄNGE
       cmp.b 2000000 START LÄNGE

   `cmp.b` muss `Total of N bytes were the same` melden. Sonst nicht neu starten, sondern ab `erase` wiederholen.

Adressen vor dem Eingeben zweimal prüfen. Ein `erase` auf die falschen Sektoren kann U-Boot zerstören.

## Unser System installieren

So am 31.12.2026 am Gerät durchgeführt. Die Platten sind ausgebaut, weil das serielle Kabel steckt.

1. `rootfs.squashfs` nach dem Ablauf oben in den Bereich System schreiben.
2. Den Bereich Config löschen (5 Sektoren):

       protect off fff60000 ffffffff
       erase fff60000 ffffffff

3. Den Kernel **nur ins RAM** laden und testen. Das Flash-Kernel bleibt dabei noch das von QNAP:

       loadb 2000000
       (Übertragung von cuImage.ts201-nas, Prüfsumme vergleichen)
       bootm 2000000

   Erwartet: Login-Prompt `ts201 login:` und die Weboberfläche im Netz. Die Status-LED wird grün.

4. Neu starten, Autoboot abbrechen, den Kernel erneut ins RAM laden (der Neustart hat ihn überschrieben) und nach dem Ablauf oben in den Bereich Kernel schreiben.
5. `bootcmd` ändern, weil U-Boot sonst ein Ramdisk ab `ff200000` lädt:

       setenv bootcmd bootm ff000000
       printenv bootcmd
       saveenv
       reset

Zwischen Schritt 1 und 5 startet das Gerät nicht selbständig: Der QNAP-Kernel findet seine Ramdisk nicht (`Bad Magic Number`) und startet immer wieder neu. Das schadet nicht; Enter gedrückt halten führt zu U-Boot.

## Neue Version per Kabel

So am 01.01.2027 am Gerät durchgeführt.

Für ein schon installiertes Gerät, wenn das [Update über die Weboberfläche](../handbuch/Bedienung.md#aktualisieren) nicht geht. Noch nötig beim Wechsel von 0.1.0 auf 0.2.0, weil 0.1.0 Kernel und System schreibschützt.

1. `rootfs.squashfs` in den Bereich System schreiben.
2. `cuImage.ts201-nas` in den Bereich Kernel schreiben.
3. `reset`.

Config **nicht** löschen, sonst sind Einstellungen und Schlüssel weg. `bootcmd` bleibt.

## Zurück zu QNAP

Am Gerät noch nicht erprobt.

Kernel (`mtd0.bin`), System (`mtd1.bin`) und Config (`mtd5.bin`) wie oben aus der Sicherung schreiben, dann:

    setenv bootcmd bootm ff000000 ff200000
    saveenv
    reset
