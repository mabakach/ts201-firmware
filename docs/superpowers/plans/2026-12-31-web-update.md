# Update über die Weboberfläche Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Kernel und System lassen sich als eine Datei in der Weboberfläche hochladen und vom Gerät ins Flash schreiben.

**Architecture:** Der Build erzeugt ein Paket aus Textkopf, Kernel und System. `ts201-web serve` nimmt es an, prüft es und zeigt die Versionen; nach der Bestätigung startet es `ts201-web flash`, einen eigenen Prozess, der aus dem RAM schreibt, zurückliest und neu startet.

**Tech Stack:** Rust ohne Crates (bestehendes `web/`), libc per `extern "C"`, `sha256sum` aus BusyBox, Python für das Paket, QEMU mit `block2mtd`.

**Spec:** `docs/superpowers/specs/2026-12-31-web-update-design.md`

## Global Constraints

- Geschrieben werden nur die Partitionen `Kernel` (0x200000 Byte) und `System` (0xc00000 Byte). Nie `U-Boot`, `U-Boot Config`, `Vendor`, `Config`.
- Keine neuen Crates; der Build läuft mit `--offline --locked`.
- Texte der Oberfläche deutsch, ohne Skripte (die CSP verbietet sie).
- Jedes Formular trägt das CSRF-Token; ohne Sitzung wird nichts angenommen.
- Kein Befehl am Gerät, der Flash oder Platten verändert, ohne Bestätigung des Besitzers unmittelbar davor.
- Lizenz GPL-2.0-only. Keine Schlüssel oder Passwörter im Image.
- Commits wie bisher (`board: …`, `web: …`, `tests: …`, `docs: …`), Arbeit auf Branch `web-update`.

## Review Focus

1. Abgebrochener Upload (Browser geschlossen, `/tmp` voll): kein halbes Paket bleibt, die Oberfläche bleibt bedienbar.
2. Zweimal auf „Installieren“ (Doppelklick, zweiter Tab): genau ein Schreibprozess.
3. Während des Schreibens kommt eine Änderung (Platten, Netz, Neustart, neuer Upload): abgelehnt.
4. Datenvolume ist beim Schreiben in Benutzung: nach dem Neustart kein neuer RAID-Abgleich, keine verlorenen Dateien.
5. Flash-Fehler mitten im Schreiben: kein Neustart, klare Meldung auf der seriellen Konsole.

---

## Dateien

| Datei | Aufgabe |
|---|---|
| `web/src/update/package.rs` | Paket lesen und prüfen |
| `web/src/update/flash.rs` | Sektoren schreiben und zurücklesen |
| `web/src/update/install.rs` | Ablauf von `ts201-web flash`: vorbereiten, einfrieren, schreiben, neu starten |
| `web/src/update/mod.rs` | Module, Partitionen aus `/proc/mtd` |
| `web/src/http.rs`, `web/src/serve.rs` | Datei-Upload |
| `web/src/ui/update.rs` | Seiten |
| `board/ts201/mkupdate.py`, `board/ts201/post-image.sh` | Paket beim Build |
| `tests/qemu_update.py`, `tests/test_mkupdate.py` | Tests |

---

### Task 1: Paketformat im Build

**Files:**
- Create: `board/ts201/mkupdate.py`, `board/ts201/post-image.sh`, `tests/test_mkupdate.py`
- Modify: `configs/ts201_defconfig` (`BR2_ROOTFS_POST_IMAGE_SCRIPT`), `tests/test.sh`

**Interfaces — Produces:** Paketformat. Kopf in ASCII, Zeilen mit `\n`, Ende durch eine Leerzeile, höchstens 4096 Byte, danach Kernel, danach System, sonst nichts:

```
TS201-UPDATE 1
board ts201
version <Text aus der Release-Datei>
built <Text aus der Release-Datei>
kernel <Länge dezimal> <sha256 hex>
system <Länge dezimal> <sha256 hex>

```

`mkupdate.py`: `package(kernel: bytes, system: bytes, version: str, built: str) -> bytes`; Aufruf `mkupdate.py <kernel> <system> <release-datei> <ausgabe>`. Ausgabename `ts201-<version bis zum ersten Leerzeichen>.update`.

- [ ] **Step 1: Test** `tests/test_mkupdate.py` (im Stil von `test_ts201_pic.py`): Kopf exakt wie oben für `kernel=b"\x27\x05\x19\x56" + b"k"*10`, `system=b"hsqs" + b"s"*10`; Daten folgen in der Reihenfolge Kernel, System; Kernel über 0x200000 und System über 0xc00000 brechen mit Meldung ab; fehlende Kennung bricht ab.
- [ ] **Step 2:** `python3 tests/test_mkupdate.py` → FAIL.
- [ ] **Step 3:** `mkupdate.py` und `post-image.sh` (nimmt `$1/cuImage.ts201-nas`, `$1/rootfs.squashfs`, `$TARGET_DIR/usr/share/ts201/release`).
- [ ] **Step 4:** Test → PASS; Zeile in `tests/test.sh` ergänzen; Geräte-Image bauen wie in `docs/handbuch/Image-bauen.md`, `ts201-*.update` liegt in `images/`.
- [ ] **Step 5:** Commit.

### Task 2: Paket prüfen

**Files:** Create: `web/src/update/{mod.rs,package.rs}`, `web/tests/update.rs`; Modify: `web/src/lib.rs`

**Interfaces — Consumes:** Format aus Task 1. **Produces:**

```rust
pub struct Package { pub version: String, pub built: String, pub kernel: Range<u64>, pub system: Range<u64> }
pub fn check(path: &Path) -> Result<Package, String>   // Meldung deutsch, für die Seite
pub const KERNEL_SIZE: u64 = 0x200000;
pub const SYSTEM_SIZE: u64 = 0xc00000;
```

SHA-256 über `sha256sum` mit den Daten auf der Standardeingabe.

- [ ] **Step 1: Tests**, je ein Fall: `gutes_paket` (Version, Bereiche stimmen), `falsche_kennung`, `anderes_geraet` (`board ts209`), `kopf_ohne_ende`, `datei_zu_kurz`, `datei_zu_lang`, `kernel_beschaedigt` (ein Byte geändert), `system_beschaedigt`, `kein_uimage`, `kein_squashfs`, `kernel_zu_gross`, `laenge_ueberlaeuft` (`18446744073709551615`: Fehler, kein Absturz), `von_mkupdate_erzeugt` (ruft `board/ts201/mkupdate.py` auf, `check` nimmt das Ergebnis an).
- [ ] **Step 2:** `./build.sh run sh -c 'PATH=/output/host/bin:$PATH CARGO_HOME=/tmp/cargo cargo test --offline --locked --manifest-path /src/web/Cargo.toml --target-dir /tmp/target --test update'` → FAIL.
- [ ] **Step 3:** Umsetzen.
- [ ] **Step 4:** Tests → PASS.
- [ ] **Step 5:** Commit.

### Task 3: Schreiben und zurücklesen

**Files:** Create: `web/src/update/flash.rs`; Test: `web/tests/update.rs`

**Interfaces — Produces:**

```rust
pub trait Mtd {
    fn sector(&self) -> usize;                                   // 0x20000 am Gerät
    fn size(&self) -> usize;
    fn read(&mut self, offset: usize, buf: &mut [u8]) -> std::io::Result<()>;
    fn erase(&mut self, offset: usize) -> std::io::Result<()>;   // ein Sektor
    fn write(&mut self, offset: usize, data: &[u8]) -> std::io::Result<()>;
}
pub struct Device;                       // /dev/mtdN
impl Device { pub fn open(number: u8, size: usize, sector: usize) -> std::io::Result<Device>; }
pub fn write_image(mtd: &mut dyn Mtd, image: &[u8]) -> Result<usize, String>   // Anzahl geschriebener Sektoren
```

Der Rest nach dem Image wird mit `0xff` verglichen und geschrieben. `MEMERASE` ist auf PowerPC `0x80084d02`, sonst `0x40084d02` (`cfg(target_arch = "powerpc")`).

- [ ] **Step 1: Tests** mit einem Speicher-Flash, dessen `write` ohne `erase` nur Bits löscht: `schreibt_image`; `gleiche_sektoren_bleiben` (zweiter Lauf → `Ok(0)`, kein `erase`); `ein_fehlversuch_wird_wiederholt`; `dreimal_falsch_ist_ein_fehler` (Meldung nennt den Offset, danach keine weiteren Sektoren); `image_groesser_als_partition` → Fehler ohne `erase`.
- [ ] **Step 2:** FAIL. **Step 3:** Umsetzen. **Step 4:** PASS. **Step 5:** Commit.

### Task 4: `ts201-web flash` und QEMU-Test ohne Web

**Files:** Create: `web/src/update/install.rs`, `tests/qemu_update.py`; Modify: `web/src/update/mod.rs`, `web/src/main.rs` (Befehl und `USAGE`), `board/ts201/linux.fragment` (`CONFIG_BLOCK2MTD=y`, `CONFIG_MTD=y`, `CONFIG_MTD_BLOCK=y`), `tests/test.sh`

**Interfaces — Consumes:** `check`, `write_image`, `Device`. **Produces:**

```rust
pub fn partitions(proc_mtd: &str) -> Result<(Mtdinfo /*Kernel*/, Mtdinfo /*System*/), String>  // Name, Grösse, Sektor geprüft
pub fn ready(proc_mtd: &str, cmdline: &str) -> Result<(), String>   // root= ist der mtdblock der Partition System
pub fn install(package: &Path) -> Result<(), String>                // kehrt nur im Fehlerfall zurück
```

Ablauf von `install`, in dieser Reihenfolge:
1. `ready`, dann das ganze Paket ins RAM lesen und erneut prüfen; beide `/dev/mtdN` öffnen.
2. Eigene Sitzung (`setsid`), `SIGHUP`, `SIGINT`, `SIGTERM`, `SIGPIPE` ignorieren.
3. `ts201-pic led-red`, `S60ksmbd stop`, Datenvolumes aushängen (sonst nur lesend), `/config` nur lesend, `sync`.
4. `/bin/busybox`, die C-Bibliothek und den dynamischen Lader mit `mmap` + `mlock` festhalten (damit `init` nie vom überschriebenen Flash nachlädt), dann `mlockall`.
5. `kill(-1, SIGSTOP)`, eine Sekunde warten.
6. System schreiben, dann Kernel. Ab hier kein Programm starten und keine Datei aus dem System öffnen.
7. Erfolg: `reboot(RB_AUTOBOOT)`. Fehler: Meldung auf `/dev/console`, kein Neustart, für immer schlafen.

Vor Schritt 5 führt jeder Fehler zu `Err` und unverändertem Flash.

- [ ] **Step 1: Unit-Tests** `partitions`/`ready` mit dem `/proc/mtd` des Geräts: passt; `System` fehlt; `System` falsche Grösse; `root=/dev/ram0` → Fehler; `root=/dev/mtdblock0` bei System = mtd1 → Fehler.
- [ ] **Step 2:** FAIL. **Step 3:** `partitions`, `ready`, `install`, Befehl `flash <paket>`.
- [ ] **Step 4:** Unit-Tests PASS.
- [ ] **Step 5: QEMU-Test** `tests/qemu_update.py`: drei Platten `system.img` (12 MiB, `rootfs.squashfs` am Anfang, Rest `0xff`), `kernel.img` (2 MiB), Config wie in `qemu_persist.py`; die ersten zwei werden per `block2mtd.block2mtd=` mit Sektor 128 KiB und Namen `System` und `Kernel` zu MTD (Syntax in `drivers/mtd/devices/block2mtd.c` der 6.18 nachsehen), `root=/dev/mtdblock0`. Das neue System entsteht mit `unsquashfs`/`mksquashfs -comp xz` und Version `9.9.9` in `usr/share/ts201/release`, der Kernel ist `27 05 19 56` + 1 MiB Muster. Prüfungen: `ts201-web flash` eines beschädigten Pakets ändert nichts und meldet Fehler; gutes Paket → Gast startet neu (`-no-reboot` beendet QEMU); nach neuem Start Version `9.9.9`, `kernel.img` beginnt mit dem neuen Kernel, Datei in `/config` und SSH-Hostschlüssel unverändert.
- [ ] **Step 6:** `./build.sh ts201_qemu_defconfig && ./build.sh linux-reconfigure all && ./build.sh run python3 /src/tests/qemu_update.py` → `0 check(s) failed`. Zeile in `tests/test.sh`.
- [ ] **Step 7:** Commit.

### Task 5: Upload

**Files:** Modify: `web/src/http.rs`, `web/src/serve.rs`, `web/src/ui/mod.rs`, `board/ts201/system-overlay/etc/lighttpd/lighttpd.conf`; Test: `web/tests/http.rs`

**Interfaces — Produces:**

```rust
pub struct Request { /* wie bisher */ pub upload: Option<PathBuf> }
pub const UPLOAD_LIMIT: u64 = 16 * 1024 * 1024;
/// Liest den Kopf; `accept` bekommt ihn und nennt das Ziel oder lehnt mit einem Status ab.
/// Nur für POST /update mit multipart/form-data; die Felder ausser der Datei landen in `form`.
pub fn read_with(stream: &mut impl BufRead, accept: impl FnOnce(&Request) -> Result<PathBuf, u16>) -> Result<Request, u16>
pub fn ui::accept_upload(state: &mut State, request: &Request) -> Result<PathBuf, u16>   // Sitzung, nicht busy, nicht am Installieren
```

Das Ziel ist `<root>/tmp/ts201-update.pkg`. Das CSRF-Token steht im Formular vor der Datei und wird geprüft, bevor die Datei geschrieben wird. Die Datei wird in Blöcken kopiert. lighttpd: in `$HTTP["url"] == "/update"` `server.max-request-size = 16384`, sonst bleibt 64.

- [ ] **Step 1: Tests** in `web/tests/http.rs`: `upload_schreibt_die_datei` (Inhalt byteweise gleich, enthält `\r\n--` mitten in den Daten); `abgebrochener_upload_hinterlaesst_nichts`; `zu_grosser_upload` → 413; `abgelehnt_vor_dem_lesen` (`accept` liefert 403, keine Datei); `token_fehlt_oder_nach_der_datei` → 403; `andere_adresse_bleibt_bei_64_kib`.
- [ ] **Step 2:** FAIL. **Step 3:** Umsetzen; `read` bleibt für alles andere.
- [ ] **Step 4:** alle Cargo-Tests PASS. **Step 5:** Commit.

### Task 6: Seiten

**Files:** Create: `web/src/ui/update.rs`; Modify: `web/src/ui/{mod.rs,system.rs,html.rs}`, `web/src/main.rs`; Test: `web/tests/ui.rs`

**Interfaces — Consumes:** `check`, `ready`, `Request.upload`. **Produces:** `System::install(&self, package: &Path) -> Result<(), String>` (Gerät: `ready`, dann `ts201-web flash <paket>` mit `setsid` und ohne Ein-/Ausgabe starten); `html::upload_form(action, csrf, fields)`.

Seiten: `GET /system` hat den Abschnitt „Aktualisieren“ mit Dateifeld; `POST /update` prüft und zeigt „Installiert: … / Neu: … vom …“, den Warnsatz „Nicht ausschalten. Fällt während des Schreibens der Strom aus, braucht das Gerät das serielle Kabel.“ und die Knöpfe „Installieren“ (`POST /update/install`) und „Verwerfen“ (`POST /update/discard`). Nach dem Start: „Das Gerät wird aktualisiert. Nicht ausschalten; nach einigen Minuten neu laden.“ `State.installing` lässt `idle()`, Neustart und Upload scheitern.

- [ ] **Step 1: Tests:** `system_bietet_update_an`; `gutes_paket_zeigt_versionen` (Version escaped); `schlechtes_paket_meldet_und_wird_geloescht`; `installieren_startet_einmal` (zweites `POST` → kein zweiter Aufruf); `installieren_bei_laufender_plattenaktion_abgelehnt`; `installieren_bei_offener_netzaenderung_abgelehnt`; `fehler_beim_start_laesst_alles_bedienbar`; `waehrend_installation_keine_aenderung` (Neustart, Upload, `/storage/create`); `verwerfen_loescht`; `ohne_sitzung_weiterleitung`.
- [ ] **Step 2:** FAIL. **Step 3:** Umsetzen.
- [ ] **Step 4:** Cargo-Tests PASS. **Step 5:** Commit.

### Task 7: Ganzer Weg in QEMU

**Files:** Modify: `tests/qemu_update.py`

- [ ] **Step 1:** Prüfungen ergänzen, Aufbau aus Task 4 mit HTTPS wie in `qemu_web.py` und einem RAID-1-Volume mit einer Datei: Upload ohne Anmeldung abgelehnt; beschädigtes Paket zeigt Meldung; gutes Paket zeigt `9.9.9`; „Installieren“ → Neustart; danach neue Version auf `/info`, Passwort der Oberfläche gilt, Datei auf dem Volume vorhanden, `storage status` `clean` ohne `resync`.
- [ ] **Step 2:** `sh tests/test.sh` (nach `./build.sh all` mit dem QEMU-Defconfig) → alles PASS, `== all done`. **Step 3:** Commit.

### Task 8: Version und Doku

**Files:** Modify: `VERSION` (`0.2.0`), `docs/handbuch/{Bedienung,Image-bauen,Installation,Aufbau,Tests,Fehlersuche,Versionen-und-Aktualisieren,README}.md`, `README.md`

- [ ] **Step 1:** Doku: Paket bauen, Update durchführen, was bleibt, wann das Kabel nötig wird. Stand „in QEMU geprüft“.
- [ ] **Step 2:** `sh tests/test.sh` und Geräte-Image bauen (`tests/test_ts201_flash.py`) → PASS, `ts201-0.2.0.update` vorhanden. **Step 3:** Commit.

---

## Abnahme am Gerät (mit dem Besitzer, nach dem Merge)

Kabel gesteckt, Platten ausgebaut. Jeder Schreibbefehl einzeln bestätigt.

1. Kernel und System von 0.2.0 wie in `docs/hardware/ts201-wiederherstellung.md` über Serial schreiben.
2. Paket mit anderer Version bauen (gleicher Stand, `VERSION` 0.2.1) und über die Oberfläche installieren; Konsole mitlesen.
3. Erwartet: LED rot, Neustart von selbst, LED grün, `/info` zeigt 0.2.1, Passwort und SSH-Schlüssel gelten.
4. Ein zweites Update zurück auf 0.2.0.
5. Danach Platten einbauen: ein Update mit eingehängtem RAID, Daten und `storage status` prüfen. Erst jetzt kommt das Kabel weg.
6. Doku auf „am Gerät geprüft“ setzen.
