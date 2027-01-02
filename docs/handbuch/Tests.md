# Tests

## Alles für QEMU

Nach dem Bau mit `ts201_qemu_defconfig`:

    tests/test.sh

Bricht beim ersten fehlgeschlagenen Schritt ab.

| Test | prüft |
|---|---|
| `tests/test_check_defconfig.py` | das Prüfskript für die Konfiguration selbst |
| `tests/test_check_updates.py` | Berichte über neue Versionen und CVEs, Pflege der Issues (gegen ein nachgestelltes `gh`) |
| `tests/test_backup_flash.sh` | die Flash-Sicherung gegen ein nachgestelltes Gerät |
| `tests/test_ts201_pic.py` | `ts201-pic` und die LED-Anzeige bei RAID-Fehlern, gegen ein Pseudo-Terminal |
| `tests/test_mkupdate.py` | Kopf des Update-Pakets, was beim Bau abgelehnt wird |
| `scripts/check-config.sh kernel` | alle verlangten Buildroot- und Kernel-Optionen sind gesetzt |
| `tests/cpu_603e.py` | alle Programme des Images laufen mit `qemu-ppc -cpu 603e` |
| `tests/test_image_size.py` | SquashFS höchstens 12 MB |
| `tests/test_qemu_console.py` | der Testaufbau übersteht eine stehende serielle Ausgabe |
| `tests/qemu_smoke.py` | Start, Grundfunktionen, SSH nur mit Schlüssel, kein NFS |
| `cargo test` (im Container) | Platteninventar, Konfigurationsparser, erzeugte Dienstdateien, Kommandozeile, HTTP, Seiten der Weboberfläche, Vollständigkeit der Sprachdateien, Zeitzonen |
| `tests/test_fallback_check.sh` | ungültige Rückfallwerte brechen den Bau ab |
| `tests/qemu_network.py` | Rückfalladresse ohne DHCP, Ablösung durch eine spätere Zusage, vergebene Adresse, Ankündigung per mDNS |
| `tests/qemu_boot.py` | nur lesbares Root, `/config` bleibt über Neustarts |
| `tests/qemu_persist.py` | SSH-Host-Schlüssel und Anmeldeschlüssel bleiben |
| `tests/qemu_update.py` | Update auf einem System, das aus einem nachgestellten Flash läuft: per Befehl und über die Weboberfläche, mit gespiegeltem Volume |
| `tests/qemu_disks.py` | RAID 1/0 und Einzelplatten, Ausfall und Ersatz, fremde Platten unverändert |
| `tests/qemu_services.py` | SMB-Rechte, Passwörter, fehlende Volumes, fehlerhafte Konfiguration |
| `tests/qemu_web.py` | HTTPS, Zertifikat, Anmeldung, Netzänderung mit Rücknahme, Benutzer, Freigaben, Platten, SSH-Schlüssel, Uhr, Neustart |
| `tests/qemu_health.py` | SMART-Zustand, Plattenausfall im Protokoll, Speicher bei 200 MiB über SMB |

## Einzeln

| Test | Aufruf | prüft |
|---|---|---|
| Build-Skript | `sh tests/test_build_sh.sh` | Speicherprüfung, Konfigurationsprüfung, Volumes |
| Kermit-Skript | `python3 tests/test_send_kernel.py` | Übertragung startet (auf einem Pseudo-Terminal; ohne `kermit` übersprungen) |
| Geräte-Image | `TS201_OUTPUT=ts201-output-ram ./build.sh run python3 /src/tests/test_ts201_image.py` | Format, Ladeadresse, Grösse, Device Tree, alle Partitionen nur lesbar |
| Flash-Image | `TS201_OUTPUT=ts201-output-nas ./build.sh run python3 /src/tests/test_ts201_flash.py` | Kernel höchstens 2 MB, System höchstens 12 MB, feste Kernel-Befehlszeile, nur `Kernel`, `System` und `Config` beschreibbar |

Ein einzelner Systemtest: `./build.sh run python3 /src/tests/qemu_disks.py`

## Grenzen

- Kein QEMU-Board startet den Kernel auf einem 603e. Die Systemtests nutzen eine CPU 750; der Kernel auf dem 603e ist erst am Gerät prüfbar.
- QEMU bildet weder Flash, SATA-Chip, Netzwerkchip, Uhr noch den Mikrocontroller des TS-201 nach.
- Das Flash für `qemu_update.py` ist reserviertes RAM (`phram`). Löschzeiten und Fehler eines echten NOR-Flashs zeigt das nicht.
- Der Speicherbedarf ist nur in QEMU gemessen (CPU 750, anderer Netz- und Plattenchip).
- Grosse Schreibvorgänge lassen das System in QEMU für 10 Sekunden und mehr nicht antworten; ein SMB-Client mit 20 Sekunden Geduld bricht dann gelegentlich ab. Der Speichertest wartet darum länger. Ob das am Gerät auch passiert, ist offen.

## Von Hand in QEMU ausprobieren

Zwei leere Platten und ein Konfigurationsspeicher, alles nur für diesen Lauf:

    ./build.sh run sh -c 'truncate -s 64M /tmp/config.img &&
      /output/host/sbin/mkfs.ext4 -q -F -L ts201-config /tmp/config.img &&
      truncate -s 2G /tmp/a.img /tmp/b.img &&
      qemu-system-ppc -M g3beige -cpu 750 -m 128 -nographic -vga none \
        -kernel /output/images/vmlinux -append "console=ttyS0 rootwait root=/dev/sda" \
        -drive file=/output/images/rootfs.squashfs,format=raw,if=ide,index=0,snapshot=on \
        -drive file=/tmp/config.img,format=raw,if=ide,index=1 \
        -drive file=/tmp/a.img,format=raw,if=ide,index=2 \
        -drive file=/tmp/b.img,format=raw,if=ide,index=3 \
        -nic user,model=rtl8139'

Anmelden als `root`. Die leeren Platten heissen `sdc` und `sdd`. QEMU beenden mit `Ctrl-A x`.

## Seiten ansehen

`TS201_PAGES=<Verzeichnis> cargo test --test ui -- --ignored pages_for_a_look` schreibt die Seiten mit Beispieldaten als HTML-Dateien, auf Deutsch und Englisch. So lässt sich das Layout in einem Browser ohne Gerät prüfen, auch schmal.
