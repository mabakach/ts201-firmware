# Build-Umgebung Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Ein Befehl baut auf dem Mac ein PowerPC-603e-System, das in QEMU startet und die Dienste und Rust-Programme der späteren Firmware enthält.

**Architecture:** Buildroot liegt nicht im Repo. Ein Container lädt den festgelegten Stand und baut mit diesem Repo als `BR2_EXTERNAL`-Baum. Download- und Ausgabeverzeichnis liegen in benannten Volumes, weil das Mac-Dateisystem Gross- und Kleinschreibung nicht unterscheidet.

**Tech Stack:** Podman, Debian-Container, Buildroot 2026.02.3, Linux 6.18.71, glibc, Rust 1.88.0 (aus Buildroot), QEMU `g3beige`, Python mit pexpect.

**Spec:** `docs/superpowers/specs/2026-12-29-ts201-firmware-design.md`

Dies ist Plan 1 (Etappe 1 der Spec). Weitere Pläne folgen für: Inbetriebnahme am Gerät (Etappen 2 bis 5 und 8), Systemdienste (Etappe 6), Weboberfläche (Etappe 7).

## Global Constraints

- Buildroot: Tag `2026.02.3`, Commit `679b9ead7620bbf193620d1ebf56f53c1764d37a`.
- Linux `6.18.71`, SHA-256 `d11c81147c62c5e79497a5b21c53e157cc76ffca768b677f52d8433664896536`.
- Zielarchitektur: `BR2_powerpc=y`, `BR2_powerpc_603e=y`, glibc.
- QEMU läuft mit 128 MB RAM.
- `orig/` kommt nicht ins Git.
- Code und Kommentare englisch, Dokumentation deutsch.

## Review Focus

- Build nach Abbruch erneut gestartet: läuft weiter, kein manuelles Aufräumen.
- Zu wenig Speicher in der Podman-VM: `build.sh` bricht vor dem Build mit klarer Meldung ab.
- Defconfig-Option wird von Kconfig still verworfen (fehlende Abhängigkeit): Build muss scheitern.
- Programm mit Instruktionen, die der 603e nicht kennt: fällt im Test auf, nicht erst am Gerät.
- QEMU-Start hängt: Test endet nach Zeitlimit mit Konsolenausgabe.

---

### Task 1: Container und Build-Skript

**Files:**
- Create: `build/Containerfile`, `build.sh`, `tests/test_build_sh.sh`

**Interfaces:**
- Produces: `./build.sh <make-target...>` führt `make` in Buildroot aus (`O=/output`, `BR2_EXTERNAL=/src`, `BR2_DL_DIR=/dl`). `./build.sh shell` öffnet eine Shell. Image `ts201-build`, Volumes `ts201-output`, `ts201-dl`. Repo ist im Container unter `/src` nur lesbar eingebunden.

- [ ] **Step 1: VM-Speicher prüfen**

Run: `podman info --format '{{.Host.MemTotal}}'`
Die VM hat derzeit rund 3,7 GB. Gebraucht werden 8 GB. Das Ändern stoppt alle laufenden Container, deshalb zuerst den Besitzer fragen, dann:
`podman machine stop && podman machine set --memory 8192 && podman machine start`

- [ ] **Step 2: Test schreiben** (`tests/test_build_sh.sh`)

```sh
#!/bin/sh
# build.sh must refuse to run when the VM has too little memory.
cd "$(dirname "$0")/.." || exit 1
out=$(TS201_MIN_MEM_BYTES=999999999999 ./build.sh help 2>&1)
status=$?
[ "$status" -eq 1 ] || { echo "FAIL: status $status"; exit 1; }
echo "$out" | grep -q "not enough memory" || { echo "FAIL: $out"; exit 1; }
echo PASS
```

- [ ] **Step 3: Test laufen lassen.** `sh tests/test_build_sh.sh`, erwartet `FAIL: status 127`.
- [ ] **Step 4: Implementieren.** `build/Containerfile`: `debian:trixie`, Buildroot-Pflichtpakete laut Handbuch, dazu `git qemu-system-ppc python3-pexpect`, Benutzer ohne Root-Rechte, Buildroot nach `/buildroot` geklont; der Build des Images bricht ab, wenn `git rev-parse HEAD` nicht dem Commit aus Global Constraints entspricht. `build.sh`: Mindestspeicher `TS201_MIN_MEM_BYTES` (Default `7500000000`), Meldung `error: not enough memory in podman VM`, baut das Image und ruft `make` auf.
- [ ] **Step 5: Tests.** `sh tests/test_build_sh.sh` meldet `PASS`. `./build.sh help` endet mit Status 0.
- [ ] **Step 6: Commit** `build: add containerised Buildroot wrapper`

### Task 2: Basissystem in QEMU

**Files:**
- Create: `external.desc` (`name: TS201`), `external.mk`, `Config.in`, `configs/ts201_qemu_defconfig`, `board/ts201/linux.fragment`, `board/ts201/patches/linux/linux.hash`, `scripts/check-defconfig.py`, `tests/qemu_smoke.py`, `tests/test.sh`

**Interfaces:**
- Consumes: `./build.sh` aus Task 1.
- Produces:
  - `tests/test.sh` startet im Container `tests/qemu_smoke.py`.
  - `qemu_smoke.py` stellt `run(cmd: str) -> tuple[int, str]` (Exit-Status, Ausgabe im Gastsystem) und eine Liste `CHECKS: list[tuple[str, str]]` (Befehl, regulärer Ausdruck) bereit. Spätere Tasks hängen nur an `CHECKS` an.
  - `scripts/check-defconfig.py <defconfig> <.config>`: Status 1 und Liste, wenn eine Zeile der Defconfig in `.config` fehlt.

- [ ] **Step 1: Test schreiben.** `tests/qemu_smoke.py` startet

```
qemu-system-ppc -M g3beige -cpu 750 -m 128 -nographic -snapshot
  -kernel /output/images/vmlinux
  -drive file=/output/images/rootfs.ext2,format=raw
  -append "console=ttyS0 rootwait root=/dev/sda"
  -nic user,model=rtl8139
```

meldet sich als `root` an, Zeitlimit 300 s, gibt bei Fehlschlag die Konsole aus. Erste Einträge:

```python
CHECKS = [
    ("uname -r", r"^6\.18\.71"),
    ("uname -m", r"^ppc$"),
    ("grep -m1 '^cpu' /proc/cpuinfo", r"750"),
    ("awk '/MemTotal/ {print ($2 < 131072)}' /proc/meminfo", r"^1$"),
]
```

- [ ] **Step 2: Test laufen lassen.** `tests/test.sh`, erwartet Fehlschlag: Kernel-Datei fehlt.
- [ ] **Step 3: Implementieren.** Defconfig nach `configs/qemu_ppc_g3beige_defconfig` von Buildroot, mit 603e, Kernel `6.18.71`, Kernel-Konfiguration von dort plus `board/ts201/linux.fragment`, `BR2_GLOBAL_PATCH_DIR="$(BR2_EXTERNAL_TS201_PATH)/board/ts201/patches"`, `BR2_DOWNLOAD_FORCE_CHECK_HASHES=y`. Das Fragment setzt `CONFIG_MD`, `CONFIG_BLK_DEV_MD`, `CONFIG_MD_RAID1`, `CONFIG_SQUASHFS`, `CONFIG_NFSD`, `CONFIG_SMB_SERVER`. Kein QEMU-Board startet diesen Kernel unverändert auf einem 603e (OpenBIOS startet nicht; `amigaone` braucht ein gepatchtes QEMU und einen gepatchten Kernel). Darum läuft der Systemtest auf `-cpu 750`, und `tests/cpu_603e.py` führt die Programme des Images mit `qemu-ppc -cpu 603e` aus (`SIGILL` ist ein Fehler; QEMU kennt für 603e und 750 dieselben Programmbefehle, der Gewinn ist, dass jedes Programm läuft). Kernel und nicht ausgeführte Codepfade werden erst am Gerät geprüft.
- [ ] **Step 4: `check-defconfig.py` einbinden.** `tests/test.sh` ruft es vor QEMU auf.
- [ ] **Step 5: Bauen und testen.** `./build.sh ts201_qemu_defconfig && ./build.sh all && tests/test.sh`, erwartet alle Checks `PASS`.
- [ ] **Step 6: Commit** `build: add QEMU target for 603e with smoke test`

### Task 3: Dienstpakete

**Files:**
- Modify: `configs/ts201_qemu_defconfig`, `tests/qemu_smoke.py`

**Interfaces:**
- Consumes: `CHECKS` aus Task 2.

- [ ] **Step 1: Checks ergänzen**

```python
    ("mdadm --version 2>&1", r"mdadm - v"),
    ("ksmbd.mountd --version 2>&1", r"ksmbd-tools version"),
    ("command -v exportfs", r"exportfs$"),
    ("lighttpd -v", r"lighttpd/1\.4.*ssl"),
    ("command -v dropbear", r"dropbear$"),
    ("smartctl --version", r"smartctl \d"),
```

- [ ] **Step 2: `tests/test.sh`**, erwartet `FAIL` beim ersten neuen Check.
- [ ] **Step 3: Pakete aktivieren:** `mdadm`, `ksmbd-tools`, `nfs-utils` (Server), `lighttpd` mit OpenSSL, `dropbear`, `smartmontools`, samt deren Abhängigkeiten.
- [ ] **Step 4: `./build.sh ts201_qemu_defconfig && ./build.sh all && tests/test.sh`**, erwartet `PASS`.
- [ ] **Step 5: Commit** `build: add NAS service packages`

Zusätzlich SSH-Anmeldung, nur mit Schlüssel.

**Files (SSH):**
- Create: `board/ts201/rootfs-overlay/etc/default/dropbear` (`DROPBEAR_ARGS="-s"`, Passwort-Anmeldung aus)
- Modify: `build/Containerfile` (`openssh-client`), `tests/qemu_smoke.py`

- [ ] **Step 6: Test schreiben.** `qemu_smoke.py` ergänzt `-nic` um `hostfwd=tcp:127.0.0.1:2222-:22`, erzeugt im Container ein temporäres ed25519-Schlüsselpaar und legt den öffentlichen Schlüssel über die Konsole in `/root/.ssh/authorized_keys` ab. Im Image liegt kein Schlüssel. Zwei Prüfungen:
  - `ssh -p 2222 -i <key> root@127.0.0.1 uname -m` gibt `ppc` aus.
  - `ssh -p 2222 -o PubkeyAuthentication=no -o BatchMode=yes root@127.0.0.1 true` scheitert, und die Fehlermeldung nennt `publickey` als einzige Methode.
- [ ] **Step 7: `tests/test.sh`**, erwartet `FAIL` bei der zweiten Prüfung (Passwort noch erlaubt).
- [ ] **Step 8: Overlay anlegen,** `BR2_ROOTFS_OVERLAY` in der Defconfig setzen.
- [ ] **Step 9: `./build.sh ts201_qemu_defconfig && ./build.sh all && tests/test.sh`**, erwartet `PASS`.
- [ ] **Step 10: Commit** `build: allow SSH login with keys only`

### Task 4: Rust-Programm für das Zielsystem

**Files:**
- Create: `package/ts201-web/Config.in`, `package/ts201-web/ts201-web.mk`, `web/Cargo.toml`, `web/Cargo.lock`, `web/src/main.rs`, `web/tests/cli.rs`
- Modify: `Config.in`, `external.mk`, `configs/ts201_qemu_defconfig`, `tests/qemu_smoke.py`

**Interfaces:**
- Produces: Paket `BR2_PACKAGE_TS201_WEB` (`cargo-package`, `TS201_WEB_SITE_METHOD = local`), Programm `/usr/bin/ts201-web`. `ts201-web --version` gibt `ts201-web 0.1.0` aus. Ohne Abhängigkeiten von Fremd-Crates; das Framework wird im Web-Plan gewählt.

- [ ] **Step 1: Tests schreiben**

```rust
use std::process::Command;

#[test]
fn prints_version() {
    let out = Command::new(env!("CARGO_BIN_EXE_ts201-web"))
        .arg("--version")
        .output()
        .unwrap();
    assert!(out.status.success());
    assert_eq!(String::from_utf8_lossy(&out.stdout), "ts201-web 0.1.0\n");
}
```

und in `CHECKS`: `("ts201-web --version", r"^ts201-web 0\.1\.0$")`.

- [ ] **Step 2: `tests/test.sh`**, erwartet `FAIL` beim neuen Check.
- [ ] **Step 3: Programm und Paket anlegen.**
- [ ] **Step 4: `./build.sh ts201_qemu_defconfig && ./build.sh all && tests/test.sh`**, erwartet `PASS`. Zusätzlich `cargo test` in `web/`, falls Cargo auf dem Mac vorhanden ist, sonst im Container.
- [ ] **Step 5: `README.md`** mit den Befehlen zum Bauen und Testen anlegen.
- [ ] **Step 6: Commit** `web: add ts201-web skeleton built by Buildroot`
