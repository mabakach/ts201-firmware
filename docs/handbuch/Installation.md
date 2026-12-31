# Installation

Am 31.12.2026 wurde ein TS-201 (Board V200) so installiert; es startet seither selbständig aus dem Flash. Ein Gerät, eine Board-Revision: es gibt keine Garantie.

Die Reihenfolge: [RAM-Start](#ram-start), [Flash sichern](#flash-sichern), [Ins Flash schreiben](#ins-flash-schreiben).

## Regeln, solange das Flash nicht gesichert ist

- In U-Boot **niemals** `saveenv`, `erase`, `protect`, `cp.b` ins Flash oder `mw` auf Flash-Adressen.
- Platten mit wichtigen Daten ausbauen oder vorher sichern.

## RAM-Start

Alles liegt danach nur im Arbeitsspeicher. Aus- und Einschalten führt zurück zur QNAP-Firmware.

1. [Image für das Gerät bauen](Image-bauen.md) (`local/cuImage.ts201`).
2. [Serielle Konsole](Serielle-Konsole.md) anschliessen.
3. Gerät einschalten, Autoboot mit einer Taste abbrechen (Prompt `=>`).
4. Den Ausgangszustand festhalten (nur lesend): `help`, `printenv`, `bdinfo`, `flinfo`.
5. In U-Boot: `loadb 2000000`
6. picocom beenden (`Ctrl-A Ctrl-X`), dann auf dem Mac:

       kermit + scripts/send-kernel.ksc /dev/cu.usbserial-XXXX local/cuImage.ts201

   Die Übertragung schafft etwa 9 KB/s, bei 6 MB also rund 11 Minuten. Die Meldung `ttclos() timeout: hangup` am Ende ist harmlos.

   Während der Übertragung zeigt `kermit` den Fortschritt (hier bei 68 %; angezeigte Rate 9044 Zeichen/s):

   ![kermit während der Übertragung des Abbilds](bilder/upload-kermit.png)

7. picocom wieder starten, dann `iminfo 2000000`. Erwartet: `Verifying Checksum ... OK`.
8. `setenv bootargs console=ttyS0,115200` (ohne `saveenv`), dann `bootm 2000000`.

Erwartet: `Linux version 6.18.71` und ein Login-Prompt. Anmeldung über die Konsole als `root`, über das Netz mit `ssh -i local/ssh/id_ed25519 root@<IP>`.

Am 30.12.2026 so am Gerät gestartet: Netzwerk mit DHCP, SSH und alle sechs Flash-Partitionen.

## Flash sichern

Vor jedem Schreiben ins Flash, aus dem laufenden RAM-System heraus, nur lesend:

    scripts/backup-flash.sh root@<IP> orig/flash-backup-JJJJ-MM-TT

`ssh` muss dabei den Schlüssel `local/ssh/id_ed25519` verwenden (zum Beispiel über `~/.ssh/config`). Die Sicherung zusätzlich an einem zweiten Ort aufbewahren.

## Ins Flash schreiben

1. Flash sichern (oben) und die Sicherung an zwei Orten ablegen.
2. [Image fürs Flash bauen](Image-bauen.md#image-fürs-flash).
3. Schreiben nach [Flash schreiben und zurück zu QNAP](../hardware/ts201-wiederherstellung.md). Die Übertragungen dauern zusammen rund 25 Minuten.
4. Nach dem Neustart im Browser `https://ts201.local` öffnen und sofort das Passwort vergeben.

U-Boot und der Vendor-Bereich bleiben unverändert. In der U-Boot-Umgebung ändert sich nur `bootcmd`.

Spätere Versionen werden [über die Weboberfläche](Bedienung.md#aktualisieren) installiert.
