# Aufbau

## Flash

Basisadresse `0xff000000`, Aufteilung am Gerät bestätigt.

| Bereich | Offset | Grösse | Inhalt |
|---|---|---|---|
| Kernel | `0x000000` | 2 MB | |
| System | `0x200000` | 12 MB | SquashFS, nur lesbar |
| Vendor | `0xe00000` | 1 MB | unberührt |
| U-Boot | `0xf00000` | 256 KB | unberührt |
| U-Boot-Umgebung | `0xf40000` | 128 KB | unberührt |
| Konfiguration | `0xf60000` | 640 KB | JFFS2 auf `/config` |

Die Platten tragen nur Daten. Das System läuft auch ohne Platten.

## Laufzeit

| Ort | Art | Inhalt |
|---|---|---|
| `/` | SquashFS, nur lesbar | System |
| `/config` | JFFS2 am Gerät; in QEMU Platte mit Label `ts201-config`; sonst tmpfs mit Warnung | `ts201.conf`, SSH-Schlüssel, SMB-Passwörter, Passwort und Zertifikat der Oberfläche |
| `/run/ts201` | tmpfs | erzeugte Dateien der Dienste |
| `/data/vol1`, `/data/vol2` | ext4 | Daten |

Startreihenfolge: `S02modules` (Treiber, nur am Gerät), `S05storage` (Volumes), `S30persist` (Schlüssel), `S35apply` (Konfiguration), `S40network`, `S40tls` (Zertifikat), `S44led` (Status-LED), `S45monitor` (RAID-Überwachung), `S49ntp`, `S50avahi-daemon`, `S50dropbear`, `S50lighttpd`, `S55web`, `S60ksmbd`.

`lighttpd` (Benutzer `www-data`) macht HTTPS und reicht an `ts201-web serve` (root) über `/run/ts201/web.sock` weiter.

## Update

Das Paket besteht aus einem Textkopf (`TS201-UPDATE 1`, Gerät, Version, Baudatum, je Teil Länge und SHA-256), Kernel und System (`board/ts201/mkupdate.py`). `ts201-web serve` nimmt es als `/tmp/ts201-update.pkg` an, prüft es und startet `ts201-web flash`.

Das System läuft aus der Partition, die überschrieben wird. `ts201-web flash` liest darum das ganze Paket ins RAM, beendet die Freigaben, hängt die Volumes aus, hält sich selbst und `init` im Speicher fest und stoppt alle anderen Prozesse. Dann schreibt es System und Kernel sektorweise, liest jeden Sektor zurück (bis zu drei Versuche) und startet neu. Unveränderte Sektoren bleiben stehen.

## Verzeichnisse im Repo

| Pfad | Inhalt |
|---|---|
| `build.sh`, `build/` | Build im Container |
| `configs/` | Buildroot-Konfigurationen |
| `board/ts201/` | Kernel-Patch, Kernel-Optionen, Dateien im Image |
| `package/`, `web/` | das Programm `ts201-web` (Rust, ohne Fremd-Crates) |
| `scripts/` | Schlüssel, Übertragung, Flash-Sicherung, Prüfung der Konfiguration |
| `tests/` | Tests |
| `docs/` | Entwurf, Pläne, Konfigurationsformat |

Nicht im Git: `local/` (Schlüssel, Geräte-Image), `orig/` (Sicherungen, Datenblatt).

## Sicherheit

- SSH nur mit Schlüssel; das System-Image enthält weder Schlüssel noch Passwörter.
- Die serielle Konsole meldet `root` ohne Passwort an: wer das Gerät öffnen kann, hat Vollzugriff.
- Das Gerät ist für das lokale Netz gedacht, nicht für das Internet.
- Die Weboberfläche hat ein Passwort, Sitzungen verfallen nach 30 Minuten; das Zertifikat ist selbst ausgestellt. Bis das erste Passwort vergeben ist, kann es jeder im Netz vergeben.
