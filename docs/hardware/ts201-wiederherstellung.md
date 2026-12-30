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

Reihenfolge: System, dann Config löschen, dann Kernel.

    erase fff60000 ffffffff

Danach muss `bootcmd` geändert werden, weil es sonst ein Ramdisk ab `ff200000` lädt:

    setenv bootcmd bootm ff000000
    saveenv
    reset

## Zurück zu QNAP

Kernel (`mtd0.bin`), System (`mtd1.bin`) und Config (`mtd5.bin`) wie oben aus der Sicherung schreiben, dann:

    setenv bootcmd bootm ff000000 ff200000
    saveenv
    reset
