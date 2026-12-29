# Inbetriebnahme am Gerät Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Ein aktueller Kernel startet auf dem TS-201, das Flash ist gesichert, die Hardware funktioniert, und Kernel und System werden ins Flash geschrieben.

**Architecture:** Zuerst wird nur ins RAM geladen (`loadb`, `bootm`); das Flash bleibt bis Task 6 unberührt und ist im Device Tree schreibgeschützt. Zwei Buildroot-Konfigurationen: `ts201_ram_defconfig` (`cuImage` mit initramfs, für RAM-Boot und Sicherung) und `ts201_defconfig` (Kernel und SquashFS fürs Flash). Plattform-Code und Device Tree stammen aus `qnap-ppc-qts` (TS-101) und kommen als Kernel-Patch ins Repo.

**Tech Stack:** Buildroot 2026.02.3, Linux 6.18.71, `cuboot-824x`, C-Kermit und picocom auf dem Mac, Python für Prüfskripte.

**Spec:** `docs/superpowers/specs/2026-12-29-ts201-firmware-design.md` (Etappen 2 bis 5 und 8)

## Global Constraints

- Bis und mit Task 5 wird nichts ins Flash geschrieben: in U-Boot sind `saveenv`, `erase`, `protect`, `cp.b` ins Flash und `mw` auf Flash-Adressen verboten.
- Jeder Befehl am Gerät, der Flash oder Platten verändert, braucht die Bestätigung des Besitzers unmittelbar davor.
- Platten bleiben bei diesem Plan ausgebaut oder werden nur gelesen.
- Konsole: 115200 8N1, 3,3 V. JP2 Pin 2 = GND, Pin 4 = TX des NAS, Pin 6 = RX des NAS. 3,3 V (Pin 1) bleibt unverbunden.
- U-Boot, seine Umgebung und der Vendor-Bereich bleiben unverändert.
- Flash (ab `0xff000000`): Kernel `0x000000`+`0x200000`, System `0x200000`+`0xc00000`, Vendor `0xe00000`+`0x100000`, U-Boot `0xf00000`+`0x40000`, U-Boot-Umgebung `0xf40000`+`0x20000`, Config `0xf60000`+`0xa0000`.
- Flash-Sicherungen und private Schlüssel kommen nicht ins Git (`orig/`, `local/`).
- Code und Kommentare englisch, Dokumentation deutsch.
- Aus `qnap-ppc-qts` (Commit `383474c4bbad2361ffa707b762d1e981a99a9476`) übernommene Kernel-Dateien behalten ihre SPDX-Zeile `GPL-2.0-only`.

## Review Focus

- Übertragung über die Konsole bricht ab: erneutes `loadb` genügt, das Gerät startet nach Aus/Ein wie vorher.
- Falsches Image geladen oder Kernel hängt: Aus/Ein führt zurück zur QNAP-Firmware.
- Sicherung unvollständig oder verfälscht: wird erkannt, bevor je etwas geschrieben wird.
- Kernel oder System grösser als die Flash-Partition: Build bricht ab, es wird nie abgeschnitten geschrieben.
- Flash-Aufteilung der Fremdquelle stimmt nicht: fällt vor dem ersten Schreiben auf.

**Ablauf:** Tasks 2 und 3 (Schritte 1 bis 4) brauchen das Gerät nicht und können vor Ankunft des Kabels erledigt werden. Task 6 erst, wenn Tasks 0 bis 3 des Plans Systemdienste fertig sind.

---

### Task 1: Serielle Konsole und Bestandsaufnahme

**Files:**
- Create: `docs/hardware/ts201-konsole.md`, `docs/hardware/console-log.md`

**Interfaces:**
- Produces: in `ts201-konsole.md` die Werte `bootcmd`, `bootargs`, RAM-Grösse, CPU-Takt, Flash-Typ, Sektorgrösse, Flash-Basisadresse, U-Boot-Befehlsliste, Board-Revision (JP2 Stifte oder Buchse).

- [ ] **Step 1: Anleitung schreiben.** `ts201-konsole.md`: Verdrahtung laut Global Constraints, `brew install picocom c-kermit`, `picocom -b 115200 --logfile docs/hardware/console-log.md /dev/cu.usbserial-*`, Abbruch des Autoboot mit beliebiger Taste innert 2 Sekunden.
- [ ] **Step 2: Gerät ohne Platten einschalten,** Autoboot abbrechen. Erwartet: Prompt `=>` und Banner `U-Boot 1.1.2`.
- [ ] **Step 3: Nur lesende Befehle ausführen:** `help`, `printenv`, `bdinfo`, `flinfo`, `md.b ff000000 40`, `md.b fff00000 40`, `iminfo` auf die Kernel-Adresse aus `bootcmd`.
- [ ] **Step 4: Werte eintragen** und mit den Annahmen des Device Tree vergleichen: Flash-Basis `0xff000000`, Grösse 16 MB, U-Boot bei `0xfff00000`, RAM 128 MB. Jede Abweichung wird im Dokument als Abweichung benannt und in Task 2 berücksichtigt.
- [ ] **Step 5: Ohne Änderung weiterstarten** (`boot`) und prüfen, dass die QNAP-Firmware wie vorher hochfährt.
- [ ] **Step 6: MAC-Adressen und IP-Adresse aus dem Protokoll entfernen,** dann Commit `docs: record TS-201 U-Boot environment`.

### Task 2: Kernel-Plattform und Device Tree für TS-201

**Files:**
- Create: `board/ts201/patches/linux/0001-powerpc-add-QNAP-TS-201.patch`, `board/ts201/linux-ts201.config`, `configs/ts201_ram_defconfig`, `local/overlay/root/.ssh/authorized_keys` (nicht in Git), `tests/test_ts201_image.py`
- Modify: `build.sh`, `scripts/check-config.sh`, `tests/test_build_sh.sh`, `.gitignore` (`/local/`)

**Interfaces:**
- Produces:
  - Umgebungsvariable `TS201_OUTPUT` (Name des Output-Volumes, Default `ts201-output`). Für das Gerät: `TS201_OUTPUT=ts201-output-ram`.
  - `/output/images/cuImage.ts201` (mit eingebettetem initramfs).
  - Kernel-Option `CONFIG_QNAP_TS201`, Device Tree `arch/powerpc/boot/dts/ts201.dts`, `compatible = "qnap,ts201"`.

- [ ] **Step 1: Test für `build.sh`.** In `test_build_sh.sh`: `TS201_OUTPUT=probe build all` ruft `podman run` mit `-v probe:/output` auf. Erwartet `FAIL`, dann `build.sh` anpassen, erwartet `PASS`.
- [ ] **Step 2: `check-config.sh` verallgemeinern:** bei `kernel` alle Dateien aus `BR2_LINUX_KERNEL_CONFIG_FRAGMENT_FILES` prüfen statt nur `linux.fragment`. Erwartet: `tests/test.sh` bleibt grün.
- [ ] **Step 3: Image-Test schreiben** (`tests/test_ts201_image.py`, läuft im Container):
  - `cuImage.ts201` beginnt mit dem uImage-Magic `27 05 19 56`, Ladeadresse plus entpackte Grösse liegt unter `0x02000000`, entpackte Grösse höchstens `0x800000`.
  - `dtc -I dtb -O dts` des gebauten Baums enthält `compatible = "qnap,ts201"`, `reg = <0x00 0x8000000>` im Knoten `memory`, und **jede** Flash-Partition hat `read-only`.
  - Die sechs Partitionen entsprechen den Global Constraints, sind lückenlos und ergeben zusammen `0x1000000`.
  - Die Grösse wird ausgegeben (`image: N bytes`), noch ohne Grenze.
- [ ] **Step 4: Plattform, Device Tree und Konfiguration anlegen,** dann `TS201_OUTPUT=ts201-output-ram ./build.sh ts201_ram_defconfig` und `... ./build.sh all`, Test laufen lassen, erwartet `PASS`.
  - Aus `kernel/src/qnapts.c` und `mpc8241-ts101.dts`: Namen auf TS-201, RAM 128 MB, Partitionen laut Global Constraints (`RootFS1` und `RootFS2` werden `System`), alle `read-only`.
  - `arch/powerpc/boot/wrapper`: Eintrag für `*-ts201` mit `platformo=$object/cuboot-824x.o`.
  - `linux-ts201.config`: Vorlage `kernel/common.config` und `ts101.config`, mit `CONFIG_PPC_BOOK3S_603=y`, `CONFIG_PPC_BOOK3S_604=n`, `CONFIG_KERNEL_XZ=y`; `SATA_SIL`, `R8169`, MTD (CFI AMD, physmap-of), `MD_RAID1`, `SQUASHFS` fest eingebaut.
  - `ts201_ram_defconfig`: wie die QEMU-Konfiguration für CPU und Toolchain, dazu `BR2_LINUX_KERNEL_CUIMAGE=y`, `BR2_LINUX_KERNEL_INTREE_DTS_NAME="ts201"`, `BR2_TARGET_ROOTFS_INITRAMFS=y`; Pakete nur `dropbear`, `mtd`, `i2c-tools`, `ethtool`, `hdparm` (klein halten, die Übertragung schafft etwa 11 KB/s). Overlays: `board/ts201/rootfs-overlay` und `local/overlay`.
- [ ] **Step 5: Commit** `board: add QNAP TS-201 kernel platform and device tree`

### Task 3: Kernel aus dem RAM starten

**Files:**
- Create: `scripts/send-kernel.ksc` (C-Kermit: `set line`, `set speed 115200`, `set carrier-watch off`, `set flow-control none`, `robust`, `send`)
- Modify: `docs/hardware/ts201-konsole.md`

**Interfaces:**
- Consumes: `cuImage.ts201`, Werte aus Task 1.
- Produces: Shell auf der Konsole; dokumentierte Befehlsfolge zum RAM-Boot.

- [ ] **Step 1: Image auf den Mac kopieren:** `./build.sh run cat /output/images/cuImage.ts201 > local/cuImage.ts201`.
- [ ] **Step 2: In U-Boot `loadb 2000000`,** picocom beenden, `kermit scripts/send-kernel.ksc /dev/cu.usbserial-XXXX local/cuImage.ts201`. Erwartet nach einigen Minuten `## Total Size = ...` mit der Dateigrösse.
- [ ] **Step 3: `iminfo 2000000`,** erwartet `Verifying Checksum ... OK`.
- [ ] **Step 4: `setenv bootargs console=ttyS0,115200` (ohne `saveenv`), `bootm 2000000`.** Erwartet: `Linux version 6.18.71`, Login-Prompt, `uname -m` = `ppc`, `grep -c . /proc/mtd` = `7` (Kopfzeile und 6 Partitionen).
- [ ] **Step 5: Falls nichts erscheint:** Gerät aus und ein. Dann in dieser Reihenfolge, je ein Versuch mit Eintrag ins Protokoll: `simpleImage.ts201` mit `go`; frühe Ausgabe `CONFIG_PPC_EARLY_DEBUG` über den 16550 bei `0xfc004500`; Takt- und Speicherwerte im Device Tree mit `bdinfo` abgleichen. Ursache mit superpowers:systematic-debugging suchen.
- [ ] **Step 6: Aus und ein,** prüfen, dass die QNAP-Firmware unverändert startet. Commit `board: document RAM boot of the TS-201 kernel`.

### Task 4: Flash sichern und prüfen

**Files:**
- Create: `scripts/backup-flash.sh`, `tests/test_backup_flash.sh`

**Interfaces:**
- Produces: `scripts/backup-flash.sh <ssh-ziel> <verzeichnis>` legt `mtd0.bin` bis `mtd5.bin`, `flash.bin` (16 MB, in Partitionsreihenfolge) und `SHA256SUMS` an; Exit 0 nur, wenn alles geprüft ist.

- [ ] **Step 1: Test schreiben** mit einem falschen `ssh` im `PATH`, das Partitionsdaten aus Dateien liefert:
  - vollständige Daten: Exit 0, `flash.bin` hat `16777216` Bytes;
  - eine Partition zu kurz: Exit ungleich 0, Meldung nennt die Partition;
  - zweites Lesen liefert andere Bytes: Exit ungleich 0 (`mismatch`);
  - Zielverzeichnis enthält schon eine Sicherung: Exit ungleich 0, nichts überschrieben.
- [ ] **Step 2: Test laufen lassen,** erwartet `FAIL`.
- [ ] **Step 3: Skript schreiben.** Grössen aus `/proc/mtd`, Daten aus `/dev/mtdNro`, jede Partition zweimal lesen, Summe auf dem Gerät (`sha256sum`) mit der Datei vergleichen.
- [ ] **Step 4: Test laufen lassen,** erwartet `PASS`. Commit `scripts: back up and verify the flash`.
- [ ] **Step 5: Netzwerk am Gerät** (RAM-Boot, `udhcpc -i eth0`), `scripts/backup-flash.sh root@<ip> orig/flash-backup-JJJJ-MM-TT`. Erwartet Exit 0.
- [ ] **Step 6: Inhalt gegen U-Boot prüfen:** die ersten 64 Bytes von `mtd0.bin` und `mtd3.bin` gleich den `md.b`-Ausgaben aus Task 1; `mtd3.bin` enthält die Zeichenkette `U-Boot 1.1.2`; `mtd4.bin` enthält `bootcmd=`. Stimmt das nicht, ist die Aufteilung falsch: Device Tree korrigieren, neu sichern.
- [ ] **Step 7: Besitzer legt eine zweite Kopie** auf einem anderen Datenträger ab.

### Task 5: Treiber

**Files:**
- Modify: Kernel-Patch, `board/ts201/linux-ts201.config`
- Create: `board/ts201/rootfs-overlay/usr/sbin/ts201-pic`, `docs/hardware/ts201-treiber.md`

**Interfaces:**
- Produces: `ts201-pic <beep|led-...>` für Summer und LEDs; `poweroff` und `reboot` schalten das Gerät aus bzw. neu ein. `ts201-treiber.md` mit Gerätenamen (`/dev/sda`, `eth0`, `/dev/rtc0`, `/dev/ttyS1`) und den PIC-Befehlsbytes.

Jeder Schritt: am Gerät prüfen, Ergebnis eintragen, einzeln committen.

- [ ] **Step 1: LAN.** `ethtool eth0` meldet `Speed: 1000Mb/s` am Gigabit-Switch; 100 MB über `ssh ... cat > /dev/null` ohne Fehler in `dmesg`.
- [ ] **Step 2: SATA,** mit zwei leeren Platten: `ls /sys/block` zeigt `sda` und `sdb`; `hdparm -t` je Platte; `dmesg` ohne `exception Emask`.
- [ ] **Step 3: RTC.** `hwclock -w`, Gerät 1 Minute ausschalten, `hwclock -r` zeigt die richtige Zeit.
- [ ] **Step 4: Aus und Neustart.** `reboot` landet wieder in U-Boot; `poweroff` schaltet ab (PIC-Bytes `f` und `A`, 19200 Baud auf `ttyS1`).
- [ ] **Step 5: PIC-Befehle für LEDs, Tasten und Lüfter** aus NetBSD `sys/arch/sandpoint/sandpoint/satmgr.c` (QNAP-Abschnitt) entnehmen, ins Dokument übertragen, `ts201-pic` schreiben. Am Gerät prüfen: Summer piept, Status-LED wechselt, Tastendruck erscheint beim Lesen von `ttyS1`.
- [ ] **Step 6: Temperatur und Lüfter:** `i2cdetect -y 0` und `sensors`-Geräte erfassen. Regelt der PIC den Lüfter selbst, wird das festgehalten; sonst ein eigener Task vor dem Dauerbetrieb.

### Task 6: Kernel und System ins Flash schreiben

Voraussetzungen: Task 4 erfolgreich, Task 5 Schritte 1 bis 4, Tasks 0 bis 3 des Plans Systemdienste, Besitzer bestätigt.

**Files:**
- Create: `configs/ts201_defconfig`, `docs/hardware/ts201-wiederherstellung.md`, `tests/test_ts201_flash.py`
- Modify: Device Tree, `docs/hardware/ts201-konsole.md`

**Interfaces:**
- Consumes: Sicherung aus Task 4, `bootcmd` aus Task 1, `S05storage` aus Plan Systemdienste.
- Produces: `/output/images/cuImage.ts201` (ohne initramfs) und `rootfs.squashfs` im Volume `ts201-output-nas`.

- [ ] **Step 1: Test schreiben** (`test_ts201_flash.py`): Kernel höchstens `0x200000`, SquashFS höchstens `0xc00000`, bei Verstoss `FAIL` mit beiden Zahlen; Kernel-Konfiguration hat `CONFIG_CMDLINE_FORCE=y` und die Zeile `console=ttyS0,115200 root=/dev/mtdblock1 rootfstype=squashfs ro`; im Device Tree sind nur `Kernel`, `System`, `Vendor`, `U-Boot` und `U-Boot Config` `read-only`. Erwartet `FAIL`.
- [ ] **Step 2: `ts201_defconfig` anlegen** (Dienste wie in QEMU, `BR2_TARGET_ROOTFS_SQUASHFS`, ohne initramfs; `MTD_BLOCK`, `SQUASHFS`, `JFFS2_FS` fest, `SMB_SERVER` als Modul; `CC_OPTIMIZE_FOR_SIZE`, `SLUB_TINY`). Test grün machen. Passt der Kernel nicht in 2 MB: anhalten und dem Besitzer Optionen vorlegen (`bootcmd` ändern oder Zwischenlader).
  Probe-Build vom 29.12.2026 (Kernel 6.18.71, `cuImage.ts201` ohne initramfs, Grenze 2097152 Byte). Ergebnis:

  | Schnitt | Byte | Reserve |
  |---|---|---|
  | alles fest eingebaut | 2504270 | passt nicht |
  | SCSI, ATA, SATA_SIL, MD, RAID, EXT4, R8169 als Module | 2137890 | passt nicht |
  | zusätzlich ohne KALLSYMS, DEBUG_KERNEL, ELF_CORE, PROFILING, AIO, ADVISE_SYSCALLS, VT, INPUT | 1842914 | 254238 |
  | wie oben, IPv6 als Modul | 1732064 | 365088 |
  | alles fest, ohne die genannten Funktionen und ohne IPv6 | 2067656 | 29496 |

  Gewählt wird der dritte Schnitt. Die Module liegen im SquashFS und werden beim Start vor `S05storage` und dem Netzwerk geladen. `bootcmd` bleibt unverändert.
- [ ] **Step 3: Wiederherstellung schreiben:** exakte U-Boot-Befehle, um jede gesicherte Partition per `loadb` zurückzuschreiben, mit Adressen und Sektoren aus `flinfo`. Vor jedem Schreiben `crc32` im RAM gleich der Summe auf dem Mac.
- [ ] **Step 4: `bootcmd` prüfen.** Startet es ein uImage ab `0xff000000`, bleibt die Umgebung unverändert; sonst die Änderung dem Besitzer vorlegen. Lädt es zusätzlich ein Ramdisk aus dem Flash, das vor dem Schreiben klären.
- [ ] **Step 5: Bestätigung einholen,** dann schreiben, je Abbild: `loadb 2000000`, `crc32` vergleichen, `protect off`, `erase`, `cp.b`, `cmp.b` (erwartet `Total of N bytes were the same`). Zuerst System (`0xff200000`), dann Config löschen (`0xfff60000`, 5 Sektoren), zuletzt Kernel (`0xff000000`). Erst bei Gleichheit neu starten.
- [ ] **Step 6: Kaltstart** führt ohne Eingriff ins eigene System: SSH-Anmeldung, `/config` ist JFFS2 und behält den Inhalt nach Neustart, `ts201-web storage list` zeigt die Platten. Commit `docs: flashing and recovery for the TS-201`.
