# Image bauen

## Voraussetzungen

- [Podman](https://podman.io); entwickelt auf einem Mac mit Apple Silicon.
- Mindestens 8 GB RAM in der Podman-VM (`podman machine set --memory 8192`, VM vorher stoppen). `build.sh` bricht sonst ab.
- Rund 25 GB freier Platz in der VM.
- Internetzugang beim ersten Bau.

Gebaut wird vollständig im Container (`build/Containerfile`: Debian mit festgelegtem Buildroot-Stand). Auf dem Mac wird nichts installiert.

## Die drei Konfigurationen

| Konfiguration | Zweck | Ergebnis |
|---|---|---|
| `ts201_qemu_defconfig` | das ganze System mit allen Diensten, für QEMU | `vmlinux`, `rootfs.squashfs`, `rootfs.ext2` |
| `ts201_ram_defconfig` | kleines System für den RAM-Start am Gerät | `cuImage.ts201` mit eingebautem initramfs |
| `ts201_defconfig` | das ganze System fürs Flash des Geräts | `cuImage.ts201-nas`, `rootfs.squashfs` |

## System für QEMU

    git clone https://github.com/mabakach/ts201-firmware.git
    cd ts201-firmware
    ./build.sh ts201_qemu_defconfig
    ./build.sh all

Die beiden Aufrufe müssen getrennt sein. Der erste Bau erzeugt auch die Toolchain und dauert lange.

## Rückfalladresse

Vor dem Bau lässt sich die Adresse festlegen, die ohne DHCP gilt: `local/network.conf` (nicht im Git), Zeilen `TS201_FALLBACK_ADDRESS`, `TS201_FALLBACK_GATEWAY`, `TS201_FALLBACK_DNS`. Format und Vorgaben: [Bedienung](Bedienung.md#netzwerk-und-rückfalladresse). Ein ungültiger Wert bricht den Bau ab.

## Image für das Gerät

    scripts/make-device-key.sh      # SSH-Schlüssel in local/, nie im Git
    export TS201_OUTPUT=ts201-output-ram
    ./build.sh ts201_ram_defconfig
    ./build.sh all
    ./build.sh run python3 /src/tests/test_ts201_image.py
    ./build.sh run cat /output/images/cuImage.ts201 > local/cuImage.ts201
    unset TS201_OUTPUT

Dieses Image enthält den erzeugten **öffentlichen** Schlüssel. Es ist damit persönlich und sollte nicht weitergegeben werden.

## Image fürs Flash

    export TS201_OUTPUT=ts201-output-nas
    ./build.sh ts201_defconfig
    ./build.sh all
    ./build.sh run python3 /src/tests/test_ts201_flash.py
    mkdir -p local/flash
    ./build.sh run cat /output/images/cuImage.ts201-nas > local/flash/cuImage.ts201-nas
    ./build.sh run cat /output/images/rootfs.squashfs > local/flash/rootfs.squashfs
    ./build.sh run sh -c 'cat /output/images/ts201-*.update' > local/flash/ts201.update
    unset TS201_OUTPUT

`ts201-<Version>.update` enthält Kernel und System für das [Update über die Weboberfläche](Bedienung.md#aktualisieren). Die Version steht in der Datei `VERSION`.

Der Kernel darf höchstens 2 MB gross sein, weil QNAPs U-Boot nicht mehr lädt. Was zum Start nicht nötig ist (SATA, RAID, ext4, Netzwerk, SMB-Server), liegt als Modul im System. Dieses Image enthält keine Schlüssel und Passwörter. Schreiben: [Flash schreiben und zurück zu QNAP](../hardware/ts201-wiederherstellung.md).

## Bau auf GitHub

`.github/workflows/build.yml` läuft bei jedem Push auf `main`, bei jedem Pull Request und von Hand („Run workflow“):

| Job | Inhalt |
|---|---|
| Tests in QEMU | Bau mit `ts201_qemu_defconfig`, `tests/test_build_sh.sh`, `tests/test.sh` |
| Flash image | Bau mit `ts201_defconfig`, `tests/test_ts201_flash.py`; Update-Paket, Kernel, System und `SHA256SUMS` als Download `ts201-image` |

Die Rückfalladresse kommt aus den Repository-Variablen `TS201_FALLBACK_ADDRESS`, `TS201_FALLBACK_GATEWAY` und `TS201_FALLBACK_DNS`; ohne sie gelten die Vorgaben. Die Dateien sind nicht signiert.

### Release

1. Die Version in `VERSION` erhöhen und nach `main` bringen.
2. Den Tag `v<Version>` setzen und pushen. Passt er nicht zu `VERSION`, bricht der Bau ab.
3. Sind beide Jobs grün, entsteht ein **Entwurf** eines Release mit den Dateien und den Quellen samt Lizenzen (`legal-info`).
4. Das Update-Paket am Gerät prüfen, dann den Entwurf auf GitHub veröffentlichen.

## Aktualität prüfen

Zwei Helfer melden Neuerungen. Beide ändern am Image nichts. Sie laufen erst, wenn sie auf `main` liegen.

- `.github/dependabot.yml`: Dependabot öffnet wöchentlich einen Pull Request, wenn es neue Versionen der GitHub Actions gibt.
- `.github/workflows/updates.yml`: läuft montags und von Hand („Run workflow“) und pflegt zwei Issues:

| Issue | Inhalt |
|---|---|
| Neue Versionen von Buildroot oder Linux | neuere Version von Buildroot oder dem Kernel, Ende der Kernel-Serie. Langzeitversionen von Buildroot sind nur die `.02`-Versionen ungerader Jahre; von einer solchen aus zählen nur ihre Punktversionen und die nächste Langzeitversion |
| Offene CVEs im Image | laut NVD offene Schwachstellen der Pakete auf dem Gerät; beim Kernel nur ab Bewertung 7.0 |

Ändert sich ein Bericht, kommt ein Kommentar dazu. Ist nichts mehr offen, wird das Issue geschlossen. Die CVE-Liste kennt nur Versionsnummern: ein Treffer heisst nicht, dass die TS-201 angreifbar ist.

Die Pakete kommen aus Buildroot. Neue Paketversionen und die meisten Korrekturen bringt ein Update des Tags in `build/Containerfile` (`BUILDROOT_TAG` und `BUILDROOT_COMMIT`).

## Aufrufe von `build.sh`

| Aufruf | Wirkung |
|---|---|
| `./build.sh <Ziel …>` | `make` in Buildroot mit diesem Repo als `BR2_EXTERNAL` |
| `./build.sh shell` | Shell im Build-Container |
| `./build.sh run <Befehl …>` | Befehl im Build-Container |

| Variable | Bedeutung | Vorgabe |
|---|---|---|
| `TS201_OUTPUT` | Name des Ausgabe-Volumes | `ts201-output` |
| `TS201_MIN_MEM_BYTES` | verlangter Speicher der VM | `7500000000` |
| `TS201_FALLBACK_*` | Rückfalladresse, siehe oben | `local/network.conf` |

Ausgaben liegen im Volume `ts201-output` (bzw. `TS201_OUTPUT`), Downloads in `ts201-dl`. **`podman volume prune` löscht beide**, wenn gerade kein Container läuft.

## Nach Änderungen

| Geändert | Befehl |
|---|---|
| `web/` | `./build.sh all` (baut `ts201-web` immer neu) |
| `board/ts201/linux.fragment` | `./build.sh linux-reconfigure all` |
| Device Tree (`board/ts201/*.dts`) | `./build.sh linux-rebuild all` |
| Defconfig | `./build.sh <name>_defconfig`, dann `./build.sh all` |
| Option eines schon gebauten Pakets | zusätzlich `./build.sh <paket>-dirclean all` |
| Paket entfernt, Toolchain geändert | `./build.sh clean`, Defconfig laden, `./build.sh all` |

Buildroot lässt Optionen mit unerfüllten Abhängigkeiten stillschweigend weg. `build.sh` prüft das und bricht ab.
