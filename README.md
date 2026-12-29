# TS-201 Firmware

Neue Firmware für das QNAP TS-201 (PowerPC 603e, 128 MB RAM), gebaut mit Buildroot.
Design: `docs/superpowers/specs/2026-12-29-ts201-firmware-design.md`.

Stand: Etappe 1. Das Image läuft in QEMU, noch nicht auf dem Gerät.

## Voraussetzungen

Podman mit mindestens 8 GB RAM in der VM.

## Bauen

    ./build.sh ts201_qemu_defconfig
    ./build.sh all

`./build.sh all` baut `ts201-web` immer neu. Nach Änderungen an\n`board/ts201/linux.fragment`: `./build.sh linux-reconfigure all`. Fehlt danach eine\nverlangte Option in der Konfiguration, bricht der Build ab.\n\nNach einem Abbruch einfach `./build.sh all` erneut starten. Ausgabe und Downloads
liegen in den Volumes `ts201-output` und `ts201-dl`.

`./build.sh shell` öffnet eine Shell im Build-Container.

## Testen

    tests/test.sh              # Konfiguration, 603e-Prüfung, Systemtest in QEMU
    sh tests/test_build_sh.sh  # Build-Skript

Kein QEMU-Board startet den Kernel auf einem 603e. Der Systemtest läuft darum auf
einer emulierten CPU 750. `tests/cpu_603e.py` führt alle Programme des Images mit
`qemu-ppc -cpu 603e` aus. QEMU kennt für 603e und 750 dieselben Programmbefehle;
der Kernel auf dem 603e ist erst am Gerät geprüft.

QEMU bildet das TS-201 nicht nach.

## Image für das Gerät (RAM-Boot)

    scripts/make-device-key.sh      # Schlüssel in local/, nie im Git
    export TS201_OUTPUT=ts201-output-ram
    ./build.sh ts201_ram_defconfig
    ./build.sh all
    ./build.sh run python3 /src/tests/test_ts201_image.py
    ./build.sh run cat /output/images/cuImage.ts201 > local/cuImage.ts201
    unset TS201_OUTPUT

## Zugang

SSH nur mit Schlüssel. Das Image enthält keinen Schlüssel.
