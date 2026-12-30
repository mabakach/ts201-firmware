# Installation

> **Eine Installation ins Flash ist noch nicht möglich.** Es fehlen eine am Gerät erprobte Flash-Sicherung, die Flash-Konfiguration und die Anleitung zur Wiederherstellung. Möglich ist heute der Start aus dem RAM, und auch der ist am Gerät noch nicht erprobt.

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

## Geplanter Weg ins Flash

1. Aus dem RAM-System alle Flash-Partitionen zweimal lesen, Prüfsummen vergleichen, Sicherung an zwei Orten ablegen.
2. Aufteilung gegen U-Boot prüfen.
3. Wiederherstellung mit den exakten U-Boot-Befehlen aufschreiben.
4. System, dann Konfigurationsbereich, zuletzt Kernel schreiben; jedes Abbild vor dem Neustart vergleichen.

U-Boot, seine Umgebung und der Vendor-Bereich bleiben unverändert. Der genaue Plan: [Inbetriebnahme](../superpowers/plans/2026-12-29-hardware-bringup.md).

Ein Risiko ist offen: U-Boot startet laut Fremdquelle nur 2 MB Kernel.

## Flash sichern

> Am Gerät noch nicht erprobt.

Läuft das System aus dem RAM und ist per SSH erreichbar:

    scripts/backup-flash.sh root@<IP> orig/flash-backup-JJJJ-MM-TT

Das Skript liest nur. Es liest jede Partition zweimal und vergleicht sie mit der Prüfsumme auf dem Gerät. Nur ein Verzeichnis mit `SHA256SUMS` enthält eine gültige Sicherung. Eine zweite Kopie gehört auf einen anderen Datenträger.
