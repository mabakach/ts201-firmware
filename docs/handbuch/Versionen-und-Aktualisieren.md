# Versionen und Aktualisieren

Stand 2027-01-01, Firmware 0.2.0.

Die Weboberfläche zeigt unter „Info“, was im laufenden Image steckt. Die Liste erzeugt der Bau selbst. Die Version des Images steht in der Datei `VERSION`, ergänzt um den Git-Commit (`-geändert` bei nicht committeten Änderungen).

## Basis

| Teil | Version | festgelegt in |
|---|---|---|
| Buildroot (LTS) | 2026.02.3, Commit `679b9ead7620bbf193620d1ebf56f53c1764d37a` | `build/Containerfile` |
| Linux-Kernel und Header | 6.18.71 (LTS) | beide Defconfigs, Prüfsummen in `board/ts201/patches/` |
| GCC | 14.3.0 | Buildroot |
| binutils | 2.44 | Buildroot |
| glibc | 2.42 | Buildroot |
| Rust | 1.88.0 | Buildroot |
| Build-Container | Debian trixie (nicht auf einen Stand festgelegt) | `build/Containerfile` |

## Im System (QEMU-Konfiguration)

| Paket | Version | Zweck |
|---|---|---|
| BusyBox | 1.37.0 | Grundwerkzeuge, `ntpd` (`board/ts201/busybox.fragment`) |
| Dropbear | 2026.91 | SSH |
| ksmbd-tools | 3.5.2 | SMB (Server im Kernel) |
| avahi | 0.8 | mDNS |
| mdadm | 4.3, mit eigenem Patch (Gerätenummern an `ioctl`) | RAID |
| e2fsprogs | 1.47.3 | ext4 |
| GPT fdisk (`sgdisk`) | 1.0.10 | Partitionen |
| smartmontools | 7.5 | Plattenzustand |
| OpenSSL | 3.6.2 | TLS |
| lighttpd | 1.4.82 | HTTPS der Weboberfläche |
| util-linux (Bibliotheken) | 2.41.4 | |
| GLib | 2.86.5 | für ksmbd-tools |
| libnl | 3.11.0 | für ksmbd-tools |
| ts201-web | 0.1.0 | Verwaltung |

Das RAM-Image für das Gerät enthält stattdessen nur BusyBox, Dropbear, `mtd-utils`, `i2c-tools`, `ethtool` und `hdparm`.

Die Liste samt Lizenzen erzeugt `./build.sh legal-info`; die installierten Versionen zeigt `./build.sh show-info`.

## Aktualisieren

Aktualisiert wird im Repo, dann wird neu gebaut und getestet. Auf das Gerät kommt die neue Version als [Update-Paket über die Weboberfläche](Bedienung.md#aktualisieren). Vor einem Release die Datei `VERSION` erhöhen.

### Buildroot (und damit alle Pakete)

Die Paketversionen folgen dem Buildroot-Stand. Sicherheitskorrekturen kommen mit neuen Punktversionen der LTS-Reihe `2026.02.x`.

1. Commit des neuen Tags ermitteln:

       git ls-remote https://gitlab.com/buildroot.org/buildroot.git 'refs/tags/2026.02.*^{}'

2. In `build/Containerfile` `BUILDROOT_TAG` und `BUILDROOT_COMMIT` ändern. Der Bau bricht ab, wenn beide nicht zusammenpassen.
3. Sauber neu bauen und testen:

       ./build.sh clean
       ./build.sh ts201_qemu_defconfig
       ./build.sh all
       tests/test.sh

### Kernel, neue Punktversion (6.18.x)

1. `BR2_LINUX_KERNEL_CUSTOM_VERSION_VALUE` in **beiden** Defconfigs ändern.
2. In `board/ts201/patches/linux/linux.hash` und `board/ts201/patches/linux-headers/linux-headers.hash` die Summe aus `https://cdn.kernel.org/pub/linux/kernel/v6.x/sha256sums.asc` eintragen. Ohne passende Summe lädt Buildroot nicht.
3. `clean`, bauen, testen; danach auch das Geräte-Image bauen und prüfen, weil dort der TS-201-Patch wirkt.

### Kernel, neue LTS-Reihe

Zusätzlich `BR2_PACKAGE_HOST_LINUX_HEADERS_CUSTOM_6_18` auf die neue Reihe ändern, prüfen, ob `0001-powerpc-add-QNAP-TS-201.patch` noch passt, und die Kernel-Optionen kontrollieren.

### Ein einzelnes Paket

Nicht vorgesehen. Auf die nächste Buildroot-Version warten oder einen Patch unter `board/ts201/patches/<paket>/` ablegen.

### ts201-web

Version in `web/Cargo.toml` und `package/ts201-web/ts201-web.mk` ändern. Keine Fremd-Crates.
