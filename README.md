# TS-201 Firmware

Neue, inoffizielle Firmware für das NAS QNAP TS-201 (PowerPC 603e, 128 MB RAM,
16 MB Flash), gebaut mit Buildroot und Linux 6.18. Das Projekt steht in keiner
Verbindung zu QNAP.

> **Stand: seit dem 31.12.2026 auf einem Gerät (Board V200) installiert.** Die Rückkehr
> zu QNAP ist noch ungeprüft. Wer die Firmware auf ein TS-201 schreibt,
> kann das Gerät unbrauchbar machen und Daten verlieren. Es gibt keine Garantie.

## Was es kann

| Funktion | In QEMU | Am Gerät (Board V200) |
|---|---|---|
| Start aus dem Flash, System nur lesbar, Einstellungen in `/config` | geprüft | geprüft |
| DHCP | geprüft | geprüft |
| Rückfalladresse ohne DHCP | geprüft | ungeprüft |
| mDNS (`ts201.local`) | geprüft | geprüft |
| Weboberfläche über HTTPS, Ersteinrichtung mit Passwort | geprüft | geprüft |
| Feste Netzwerkadresse mit Bestätigung | geprüft | ungeprüft |
| Benutzer | geprüft | geprüft |
| Freigaben über SMB (`ksmbd`): Datei kopieren und wieder öffnen | geprüft | geprüft |
| SSH, nur mit Schlüssel | geprüft | geprüft |
| Platten erkennen, SMART lesen | geprüft | geprüft |
| RAID 1 anlegen | geprüft | geprüft |
| RAID 0, einzelne Platten, Platte ersetzen | geprüft | ungeprüft |
| Überwachung der Platten (`storage status`, Systemprotokoll, rote LED) | geprüft, ohne LED | ungeprüft |
| Status-LED grün, Neustart, Ausschalten | nicht nachgebildet | geprüft |
| Flash sichern und schreiben per Kabel | nicht nachgebildet | geprüft |
| [Update über die Weboberfläche](docs/handbuch/Bedienung.md#aktualisieren), auch mit eingehängtem RAID 1 | geprüft | geprüft |
| Gruppen für Freigaben, Zeitzone, SMART-Detailansicht (seit 0.3.0) | geprüft | ungeprüft |
| Weboberfläche auf Deutsch und Englisch, Übersicht mit Grafiken, Layout für Mobilgeräte (seit 0.3.0) | geprüft, Layout bis 320 px in Chrome | ungeprüft |
| Zurück zu QNAP | nicht nachgebildet | ungeprüft |

Ausführliche Dokumentation: [Handbuch](docs/handbuch/README.md). Entwurf und Pläne
liegen unter `docs/superpowers/`.

## Voraussetzungen

Podman mit mindestens 8 GB RAM in der VM, rund 25 GB freier Platz.

## Bauen

    ./build.sh ts201_qemu_defconfig
    ./build.sh all

Der erste Lauf baut auch die Toolchain und dauert lange. Ausgabe und Downloads
liegen in den Volumes `ts201-output` und `ts201-dl`; ein `podman volume prune`
löscht sie.

`./build.sh all` baut `ts201-web` immer neu. Nach Änderungen an
`board/ts201/linux.fragment`: `./build.sh linux-reconfigure all`. Fehlt danach
eine verlangte Option in der Konfiguration, bricht der Build ab.
`./build.sh shell` öffnet eine Shell im Build-Container.

## Testen

    tests/test.sh              # Konfiguration, Unit-Tests, Systemtests in QEMU
    sh tests/test_build_sh.sh  # Build-Skript

Kein QEMU-Board startet den Kernel auf einem 603e. Die Systemtests laufen darum
auf einer emulierten CPU 750. `tests/cpu_603e.py` führt alle Programme des Images
mit `qemu-ppc -cpu 603e` aus. Der Kernel auf dem 603e ist erst am Gerät prüfbar.
QEMU bildet das TS-201 nicht nach.

## Bedienen

Im Browser: `https://ts201.local`. Beim ersten Besuch wird das Passwort vergeben; das Zertifikat ist selbst ausgestellt. Ohne DHCP gilt die [Rückfalladresse](docs/handbuch/Bedienung.md#netzwerk-und-rückfalladresse).

Oder per SSH.

Platten (löscht Daten, darum nur mit `--erase`):

    ts201-web storage list
    ts201-web storage create --mode raid1 --erase sda sdb
    ts201-web storage replace --erase 1 sdb
    ts201-web storage destroy --erase 1

Benutzer und Freigaben stehen in `/config/ts201.conf`, siehe
[docs/konfiguration.md](docs/konfiguration.md). Danach:

    ts201-web apply
    echo 'geheim' | ts201-web passwd anna

## Image für das Gerät (RAM-Boot)

    scripts/make-device-key.sh      # Schlüssel in local/, nie im Git
    export TS201_OUTPUT=ts201-output-ram
    ./build.sh ts201_ram_defconfig
    ./build.sh all
    ./build.sh run python3 /src/tests/test_ts201_image.py
    ./build.sh run cat /output/images/cuImage.ts201 > local/cuImage.ts201
    unset TS201_OUTPUT

Dieses Image enthält den erzeugten öffentlichen Schlüssel.

Das Image fürs Flash und die Update-Datei: [Image bauen](docs/handbuch/Image-bauen.md#image-fürs-flash),
schreiben nach [Installation](docs/handbuch/Installation.md).

## Zugang

SSH nur mit Schlüssel. Das System-Image enthält weder Schlüssel noch Passwörter.

## Lizenz

GPL-2.0-only, siehe [LICENSE](LICENSE). Die Kernel-Dateien im Patch unter
`board/ts201/patches/linux/` stammen aus einem anderen Projekt; Herkunft steht im
Patch. Die gebauten Images enthalten Software Dritter mit jeweils eigenen
Lizenzen (`./build.sh legal-info` listet sie).
