# Systemdienste Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Das System läuft nur aus Kernel und SquashFS, verwaltet die Platten selbst und stellt SMB und SSH nach einer zentralen Konfigurationsdatei bereit, vollständig in QEMU geprüft.

**Architecture:** Das Root-Dateisystem ist ein nur lesbares SquashFS (am Gerät im Flash); Veränderliches liegt in `/run` oder auf `/config`. Die Platten tragen nur Daten. `ts201-web` verwaltet Platten (`storage`) und Dienste (`apply`), damit die spätere Weboberfläche denselben Weg nutzt.

**Tech Stack:** Buildroot 2026.02.3, mdadm, sgdisk, e2fsprogs, smartmontools, ksmbd-tools, dropbear, Rust ohne Fremd-Crates, Python mit pexpect.

**Spec:** `docs/superpowers/specs/2026-12-29-ts201-firmware-design.md` (Etappe 6)

## Global Constraints

- Platten werden nur nach ausdrücklicher Bestätigung beschrieben.
- RAM 128 MB; QEMU läuft mit 128 MB.
- SSH-Anmeldung nur mit Schlüssel. Im Image liegen weder Schlüssel noch Passwörter.
- Dateifreigabe nur über SMB (`ksmbd`, nicht Samba), kein NFS.
- Kernel und System liegen im Flash: das System startet ohne initramfs von einem SquashFS, höchstens `12582912` Bytes (12 MB).
- `ts201-web` ohne Fremd-Crates.
- Code und Kommentare englisch, Dokumentation deutsch.

## Festlegungen dieses Plans

- `/config`: am Gerät die MTD-Partition `Config` (JFFS2), in QEMU eine Platte mit ext4-Label `ts201-config`. Fehlt beides: tmpfs.
- Platten: GPT, eine Partition je Platte. `raid1` und `raid0` mit `mdadm` (Metadaten 1.2), `single` ohne. Darauf ext4 mit Label `ts201-vol1` bzw. `ts201-vol2`, eingehängt unter `/data/vol1`, `/data/vol2`.
- Beim Start werden nur Volumes mit diesen Labels eingehängt. Fremde Daten bleiben unberührt.
- Der Zustand der Platten steht auf den Platten, nicht in `ts201.conf`.
- Alle Dateizugriffe laufen unter dem Sammelkonto `nas` (UID 500).

## Review Focus

- Keine, eine oder leere Platte beim Start: Gerät startet, ist per Netz erreichbar, Zustand ist sichtbar.
- Platte mit fremden Daten (etwa vom QNAP-System): wird weder eingehängt noch verändert, solange niemand das Löschen verlangt.
- `/config` leer, beschädigt oder mit fehlerhafter Datei: DHCP und SSH mit vorhandenem Schlüssel gehen.
- Stromausfall mitten in `apply` oder beim Einrichten der Platten: keine halbe Konfigurationsdatei, halbes Volume wird nicht eingehängt.
- Namen mit Zeilenumbruch, `[`, `/` oder `..`: abgelehnt, landen nie in Dienst-Konfigurationen.

---

### Task 0: NFS aus dem Image entfernen

**Files:**
- Modify: `configs/ts201_qemu_defconfig` (`BR2_PACKAGE_NFS_UTILS*` weg), `board/ts201/linux.fragment` (`CONFIG_NFSD`, `CONFIG_NETWORK_FILESYSTEMS` weg), `tests/qemu_smoke.py`

- [ ] **Step 1: Test ändern:** die Prüfungen `command -v exportfs` und `nfsd` in `/proc/filesystems` durch `command -v exportfs || echo none` = `none` und `grep -cw nfsd /proc/filesystems` = `0` ersetzen. `tests/test.sh`, erwartet `FAIL`.
- [ ] **Step 2: Pakete und Kernel-Option entfernen,** `./build.sh ts201_qemu_defconfig`, dann in einem frischen Output-Volume `./build.sh all` (Buildroot entfernt abgewählte Pakete sonst nicht). `tests/test.sh`, erwartet `PASS`. `ksmbd` muss weiter vorhanden sein.
- [ ] **Step 3: Commit** `system: drop NFS`.

### Task 1: Nur lesbares System und `/config`

**Files:**
- Create: `board/ts201/rootfs-overlay/etc/fstab`, `board/ts201/rootfs-overlay/etc/init.d/S05storage`, `tests/qemu.py` (aus `qemu_smoke.py` herausgelöst: `Guest`), `tests/qemu_boot.py`, `tests/test_image_size.py`
- Modify: `tests/qemu_smoke.py`, `tests/test.sh`, `configs/ts201_qemu_defconfig` (`BR2_TARGET_ROOTFS_SQUASHFS`, xz; ext4-Werkzeuge), `board/ts201/linux.fragment` (`CONFIG_SQUASHFS_XZ`)

**Interfaces:**
- Produces:
  - `tests/qemu.py`: `Guest(disks: list[str], root: str, snapshot: bool = True)` mit `run(cmd: str) -> tuple[int, str]`, `ssh(*options, command: str)`, `shutdown()`.
  - `/output/images/rootfs.squashfs`; `/config` eingehängt; `/run` als tmpfs.

- [ ] **Step 1: `Guest` herauslösen.** `tests/test.sh` bleibt grün.
- [ ] **Step 2: Tests schreiben:**
  - `test_image_size.py`: `rootfs.squashfs` höchstens `12582912` Bytes, gibt die Grösse aus;
  - Start vom SquashFS: `findmnt -no FSTYPE /` = `squashfs`, `touch /probe` scheitert (`Read-only file system`);
  - mit `ts201-config`-Platte: `/config` beschreibbar, Inhalt nach Neustart vorhanden;
  - ohne sie: Login erreicht, `/config` ist tmpfs, Meldung auf der Konsole.
- [ ] **Step 3: `tests/test.sh`,** erwartet `FAIL`.
- [ ] **Step 4: Implementieren.**
- [ ] **Step 5: `tests/test.sh`,** erwartet `PASS`. Commit `system: run from a read-only root`.

### Task 2: Bleibende SSH-Einstellungen

**Files:**
- Create: `board/ts201/rootfs-overlay/etc/init.d/S30persist`, `tests/qemu_persist.py`
- Modify: `board/ts201/rootfs-overlay/etc/default/dropbear`, `tests/test.sh`

**Interfaces:**
- Produces: `/config/ssh/dropbear_ed25519_host_key`, `/config/ssh/authorized_keys`; `/etc/dropbear` und `/root/.ssh` sind Verknüpfungen nach `/run/ts201/…`, die auf `/config` zeigen.

- [ ] **Step 1: Tests schreiben:** Host-Schlüssel (per `ssh-keyscan`) vor und nach Neustart gleich; ein in `/config/ssh/authorized_keys` gelegter Schlüssel erlaubt die Anmeldung nach Neustart; Passwort-Anmeldung weiterhin `Permission denied (publickey).`
- [ ] **Step 2: `tests/test.sh`,** erwartet `FAIL` beim Host-Schlüssel.
- [ ] **Step 3: Implementieren.**
- [ ] **Step 4: `tests/test.sh`,** erwartet `PASS`. Commit `system: keep SSH keys in /config`.

### Task 3: Plattenverwaltung

**Files:**
- Create: `web/src/storage.rs`, `web/tests/storage.rs`, `tests/qemu_disks.py`
- Modify: `web/src/main.rs`, `board/ts201/rootfs-overlay/etc/init.d/S05storage`, `configs/ts201_qemu_defconfig` (`sgdisk`), `tests/test.sh` (`cargo test` im Container mit dem Host-Cargo aus Buildroot)

**Interfaces:**
- Produces:

```rust
pub enum Mode { Raid1, Raid0, Single }
pub enum Health { Clean, Degraded, Resync(u8) }
pub struct Disk { pub name: String, pub bytes: u64, pub model: String,
                  pub volume: Option<u8>, pub foreign: bool }
pub struct Volume { pub index: u8, pub mode: Mode, pub disks: Vec<String>, pub health: Health }
pub fn create(mode: Mode, disks: &[String]) -> Result<(), Error>;
pub fn replace(volume: u8, new_disk: &str) -> Result<(), Error>;
pub fn destroy(volume: u8) -> Result<(), Error>;
```

  Befehle: `ts201-web storage list`, `storage create --mode raid1|raid0|single --erase <disk>…`, `storage replace --erase <volume> <disk>`, `storage destroy --erase <volume>`. Exit 0 erledigt, 2 ungültiger Aufruf oder `--erase` fehlt, 3 Platte in Benutzung oder ungeeignet.

- [ ] **Step 1: Unit-Tests** mit festgehaltenen Ausgaben von `/proc/mdstat` und `/sys/block`: `list` erkennt leere, fremde und eigene Platten; `raid1` verlangt genau zwei Platten, `raid0` zwei, `single` eine oder zwei.
- [ ] **Step 2: Systemtests** (`qemu_disks.py`, zwei leere 2-GiB-Abbilder):
  - ohne `--erase`: Exit 2, keine Partitionen;
  - zweimal dieselbe Platte, `/config`-Platte oder Root-Platte: Exit 2 bzw. 3;
  - `create --mode raid1 --erase`: `/data/vol1` eingehängt, `/proc/mdstat` `[2/2] [UU]`; nach Neustart wieder eingehängt;
  - zweiter Aufruf auf dieselben Platten: Exit 3;
  - Start mit nur einer Platte: `vol1` `degraded`, Daten lesbar; `replace` mit neuer Platte führt zu `clean`, Daten unverändert;
  - `destroy`, dann `raid0` und `single`: Volumes und Grössen wie erwartet;
  - Platte mit fremdem ext4: `list` meldet `foreign`, nach Neustart nicht eingehängt, Inhalt unverändert.
- [ ] **Step 3: `tests/test.sh`,** erwartet `FAIL`.
- [ ] **Step 4: Implementieren.** Alle Prüfungen vor dem ersten Schreibzugriff; das ext4-Label wird zuletzt gesetzt.
- [ ] **Step 5: `tests/test.sh`,** erwartet `PASS`. Commit `web: manage the disks`.

### Task 4: Konfigurationsdatei lesen und prüfen

**Files:**
- Create: `web/src/config.rs`, `web/tests/config.rs`, `docs/konfiguration.md`
- Modify: `web/src/main.rs`, `web/Cargo.toml`

**Interfaces:**
- Produces:

```rust
pub struct Config { pub hostname: String, pub network: Network, pub ssh: Ssh,
                    pub users: Vec<User>, pub shares: Vec<Share> }
pub enum Network { Dhcp, Static { address: Ipv4Addr, prefix: u8, gateway: Ipv4Addr, dns: Vec<Ipv4Addr> } }
pub struct Ssh { pub enabled: bool, pub keys: Vec<String> }
pub struct User { pub name: String, pub uid: u32 }
pub struct Share { pub name: String, pub volume: u8, pub rw: Vec<String>, pub ro: Vec<String> }
pub fn parse(text: &str) -> Result<Config, Vec<Error>>;   // Error { line: usize, message: String }
pub fn serialize(config: &Config) -> String;
```

Format:

```ini
hostname = nas
[network]
mode = dhcp
[ssh]
enabled = yes
key = ssh-ed25519 AAAA... marc
[user anna]
uid = 1000
[share photos]
volume = 1
rw = anna
```

- [ ] **Step 1: Tests schreiben:**
  - das Beispiel oben wird gelesen; `parse(&serialize(&c)) == Ok(c)`;
  - leere Datei ergibt die Vorgaben: Hostname `ts201`, DHCP, SSH an, keine Benutzer;
  - abgelehnt mit Zeilennummer: Benutzer- oder Freigabename ausserhalb `[a-z][a-z0-9_-]{0,31}`; Name `root` oder `nas`; doppelte Namen oder UID; UID ausserhalb 1000..=60000; `rw`/`ro` nennt unbekannten Benutzer; `volume` ausser 1 und 2 (Vorgabe 1); Schlüssel, der nicht mit `ssh-ed25519 ` oder `ssh-rsa ` beginnt; unbekannter Abschnitt oder Schlüssel;
  - mehrere Fehler werden alle gemeldet.
- [ ] **Step 2: Test laufen lassen,** erwartet Übersetzungsfehler (`config` fehlt).
- [ ] **Step 3: Parser schreiben.**
- [ ] **Step 4: `tests/test.sh`,** erwartet `PASS`. Format in `docs/konfiguration.md` beschreiben. Commit `web: read and validate the configuration file`.

### Task 5: Konfiguration anwenden

**Files:**
- Create: `web/src/apply.rs`, `web/tests/apply.rs`, `board/ts201/rootfs-overlay/etc/init.d/S35apply`, `tests/qemu_services.py`
- Modify: `web/src/main.rs`, `configs/ts201_qemu_defconfig`, `build/Containerfile` (`smbclient`), `tests/test.sh`

**Interfaces:**
- Consumes: `config::parse`, `/config`, Volumes aus Task 3.
- Produces:
  - `ts201-web apply [--config PATH] [--root DIR]`: schreibt `run/ts201/{passwd,group,ksmbd.conf,hostname,interfaces,authorized_keys}` unter `DIR`; Exit 0, bei Fehlern in der Datei Exit 1 und **keine** Änderung; ohne `--root` werden die Dienste neu gestartet.
  - `ts201-web passwd <user>`: liest das Passwort von der Standardeingabe, speichert es in `/config/ksmbd/ksmbdpwd.db`.
  - `/etc/passwd` und `/etc/group` sind Verknüpfungen nach `/run/ts201/`.

- [ ] **Step 1: Unit-Tests** (`apply.rs`, mit `--root` in ein temporäres Verzeichnis):
  - Freigabe `photos` mit `rw = anna`, `ro = bert`: `ksmbd.conf` enthält `[photos]`, `path = /data/vol1/photos`, `valid users = anna, bert`, `write list = anna`, `force user = nas`;
  - `passwd` enthält `root`, `nas:x:500:500` und die Benutzer mit Shell `/bin/false`;
  - fehlerhafte Datei: Exit 1, vorhandene Ausgaben unverändert;
  - jede Ausgabe wird über temporäre Datei und `rename` ersetzt.
- [ ] **Step 2: Systemtests** (`qemu_services.py`, Start vom SquashFS mit Volume, `hostfwd` von Host-Port 4450 auf 445):
  - Freigabe auf fehlendem Volume: wird nicht angeboten, `apply` meldet sie, Exit 0;
  - nach `apply` und `passwd anna`: `smbclient //127.0.0.1/photos -p 4450 -U anna%geheim -c 'put f'` gelingt, mit falschem Passwort `NT_STATUS_LOGON_FAILURE`, `bert` darf lesen, aber nicht schreiben (`NT_STATUS_ACCESS_DENIED`);
  - `ssh.enabled = no`: nach `apply` läuft kein `dropbear`;
  - Neustart: Freigaben und Passwort bestehen weiter;
  - fehlerhafte `/config/ts201.conf`: Gerät startet mit DHCP und SSH, Fehler auf der Konsole.
- [ ] **Step 3: `tests/test.sh`,** erwartet `FAIL`.
- [ ] **Step 4: Implementieren.** Die zuletzt gültige Datei liegt als `/config/ts201.conf.good` und wird genutzt, wenn die aktuelle fehlerhaft ist.
- [ ] **Step 5: `tests/test.sh`,** erwartet `PASS`. Commit `system: serve SMB and SSH from one configuration file`.

### Task 6: Überwachung und Speicherbedarf

**Files:**
- Create: `board/ts201/rootfs-overlay/etc/init.d/S45monitor`, `tests/qemu_health.py`
- Modify: `web/src/storage.rs`, `tests/test.sh`, `README.md`

**Interfaces:**
- Consumes: `Volume`, `Health`.
- Produces: `ts201-web storage status` gibt je Volume `vol1 clean|degraded|resync N%` und je Platte den SMART-Zustand (`passed|failed|unknown`) aus; Exit 1, wenn etwas nicht in Ordnung ist.

- [ ] **Step 1: Tests schreiben:**
  - gesund: `clean`, Exit 0;
  - `mdadm /dev/md0 --fail`: `degraded`, Exit 1, Meldung im `syslog` innert 70 s;
  - SMART-Auswertung aus festgehaltenen `smartctl`-Ausgaben (`passed`, `failed`, `unknown`);
  - Speicher: mit allen Diensten und einer SMB-Übertragung von 200 MiB `MemAvailable` > `40000` kB, kein `oom` in `dmesg`.
- [ ] **Step 2: `tests/test.sh`,** erwartet `FAIL`.
- [ ] **Step 3: Implementieren** (`mdadm --monitor`, Status in Rust).
- [ ] **Step 4: `tests/test.sh`,** erwartet `PASS`. `README.md` ergänzen. Commit `system: monitor the disks and check memory use`.

### Später (nicht in diesem Plan)

Weboberfläche mit TLS über `lighttpd` samt Plattenseite (Plan Weboberfläche), Firmware-Update, Schreiben ins Flash (Plan Inbetriebnahme).
