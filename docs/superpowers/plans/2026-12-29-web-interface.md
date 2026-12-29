# Weboberfläche und Netzwerk Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Das NAS holt sich per DHCP eine Adresse (sonst gilt eine Rückfalladresse), meldet sich per mDNS und wird über eine HTTPS-Oberfläche konfiguriert, vollständig in QEMU geprüft.

**Architecture:** `ts201-web serve` ist ein kleiner Dienst an einem Unix-Socket; `lighttpd` macht davor HTTPS. Die Oberfläche ändert `/config/ts201.conf` und ruft dieselben Funktionen wie die Kommandozeile (`apply`, `storage`). `avahi-daemon` meldet das Gerät im Netz.

**Tech Stack:** Buildroot 2026.02.3, BusyBox (udhcpc, ifupdown, mkpasswd, arping, ntpd), avahi, lighttpd, openssl, Rust ohne Fremd-Crates, Python mit pexpect.

**Spec:** `docs/superpowers/specs/2026-12-29-ts201-firmware-design.md` (Etappe 7, Abschnitt Netzwerk)

## Global Constraints

- `ts201-web` ohne Fremd-Crates.
- SquashFS höchstens `12582912` Bytes. RAM 128 MB; QEMU läuft mit 128 MB.
- Platten werden nur nach ausdrücklicher Bestätigung beschrieben.
- Im Image liegen weder Schlüssel noch Passwörter noch Zertifikate.
- Vorgabe: DHCP; Rückfall `192.168.1.50/24`, Gateway `192.168.1.1`, DNS `192.168.1.1 9.9.9.9`; Hostname `ts201`.
- Rückfallwerte beim Build einstellbar: `TS201_FALLBACK_ADDRESS`, `TS201_FALLBACK_GATEWAY`, `TS201_FALLBACK_DNS` aus `local/network.conf`; fehlt die Datei oder ein Wert, gilt die Vorgabe.
- Code und Kommentare englisch, Dokumentation und Oberfläche deutsch.
- Jeder Task endet mit `./build.sh all && tests/test.sh` grün und einem Commit.

## Festlegungen dieses Plans

- Dienst statt CGI: Sitzungen bleiben im Speicher, lange Vorgänge laufen nacheinander.
- `ts201-web serve` läuft als root (Platten, Netz), `lighttpd` als `www-data` und leitet an `/run/ts201/web.sock` weiter.
- Passwort der Oberfläche: SHA-512-crypt in `/config/web/password`, erzeugt mit `mkpasswd -m sha512 -P 0 -S <salz>`.
- Zertifikat: selbst signiert, EC P-256, beim ersten Start nach `/config/tls/`.
- Netzänderung in der Oberfläche: ohne Bestätigung nach 90 s zurück, auch nach einem Neustart (`/config/ts201.conf.previous`).
- Zeit: NTP-Server oder von Hand stellen; Anzeige in UTC, keine Zeitzonen.
- Die Oberfläche schreibt `ts201.conf` mit `serialize` neu; Kommentare von Hand gehen verloren.

## Review Focus

- Netz ohne DHCP, Rückfalladresse schon vergeben: das Gerät übernimmt sie nicht und meldet das im Systemprotokoll (Test in Task 1).
- DHCP-Server kommt erst später (Stromausfall, Router startet langsam): die Zusage ersetzt die Rückfalladresse (Task 1).
- Falsche feste Adresse über die Oberfläche: nach 90 s oder Neustart gilt die alte (Task 5).
- Namen und Modellbezeichnungen mit `<`, `"` oder `&` erscheinen als Text, nicht als HTML (Task 3).
- Doppelt abgeschickte oder fremde Formulare (Zurück-Taste, anderer Tab, andere Website) löschen nichts (Task 4, Task 7).

---

### Task 1: DHCP mit Rückfalladresse

**Files:**
- Modify: `web/src/config.rs`, `web/src/apply.rs`, `configs/ts201_qemu_defconfig`, `tests/qemu.py`, `tests/test.sh`, `docs/konfiguration.md`, `docs/handbuch/Bedienung.md`, `docs/handbuch/Image-bauen.md`, `build.sh`, `package/ts201-web/ts201-web.mk`, `tests/test_build_sh.sh`
- Create: `web/build.rs`, `board/ts201/system-overlay/usr/share/udhcpc/default.script.d/50-fallback`, `tests/qemu_network.py`
- Test: `web/tests/config.rs`, `web/tests/apply.rs`

**Interfaces:**
- Produces:
  - `pub struct Address { pub address: Ipv4Addr, pub prefix: u8, pub gateway: Ipv4Addr, pub dns: Vec<Ipv4Addr> }`
  - `pub enum Network { Dhcp { fallback: Address }, Static(Address) }`
  - `pub fn default_address() -> Address` (Werte aus `option_env!` der drei `TS201_FALLBACK_*`, sonst Vorgabe)
  - `local/network.conf`: Zeilen `TS201_FALLBACK_…=Wert`; `build.sh` reicht sie in den Container, `TS201_WEB_CARGO_ENV` an cargo; `web/build.rs` bricht bei ungültigem Wert ab
  - `Guest(..., network: str = "user", capture: str | None = None)`: `network` ist der QEMU-Netzbackend (`"user"` oder `"hubport,hubid=0"` ohne DHCP), `capture` eine pcap-Datei (`-object filter-dump`).

- [ ] **Step 1: Failing tests** in `web/tests/config.rs`

```rust
#[test]
fn dhcp_falls_back_to_the_default_address() {
    let config = parse("").unwrap();
    assert_eq!(config.hostname, "ts201");
    let Network::Dhcp { fallback } = config.network else { panic!() };
    assert_eq!(fallback, default_address());
    assert_eq!(fallback.address.to_string(), "192.168.1.50");
    assert_eq!(fallback.prefix, 24);
    assert_eq!(fallback.gateway.to_string(), "192.168.1.1");
}

#[test]
fn the_fallback_can_be_changed() {
    let config = parse("[network]\nmode = dhcp\naddress = 10.0.0.5/8\n").unwrap();
    let Network::Dhcp { fallback } = &config.network else { panic!() };
    assert_eq!(fallback.address.to_string(), "10.0.0.5");
    assert_eq!(fallback.gateway, default_address().gateway);
    assert_eq!(parse(&serialize(&config)).unwrap(), config);
}
```

In `web/tests/apply.rs`: bei DHCP enthält `run/ts201/interfaces` die Zeile `iface eth0 inet manual` und `-x hostname:ts201`, und `run/ts201/fallback` ist

```
ADDRESS=192.168.1.50
PREFIX=24
GATEWAY=192.168.1.1
DNS="192.168.1.1 9.9.9.9"
```

Bei `static` gibt es keine Datei `fallback`.

  Dazu in `tests/test_build_sh.sh`: mit `TS201_FALLBACK_ADDRESS=10.1.2.3/24` in `local/network.conf` (Test nutzt eine eigene Kopie) erhält `podman` die Variable; in `web/tests/cli.rs` erscheint bei gesetzter Variable deren Wert in `run/ts201/fallback`; ein Build mit `TS201_FALLBACK_ADDRESS=abc` bricht mit `TS201_FALLBACK_ADDRESS: not an address` ab. `qemu_network.py` vergleicht mit denselben Variablen wie der Build.

- [ ] **Step 2:** `./build.sh run sh -c '... cargo test ...'` (Aufruf wie in `tests/test.sh`). Expected: FAIL, `default_address` unbekannt.
- [ ] **Step 3: Implement.** `interfaces()` schreibt bei DHCP `iface eth0 inet manual` mit `up udhcpc -i eth0 -p /run/udhcpc.eth0.pid -t3 -T3 -A30 -b -R -x hostname:<name>` und `down`, das den Prozess beendet und `ip addr flush dev eth0` ausführt. `BR2_SYSTEM_DHCP` in `ts201_qemu_defconfig` darf die erzeugte Datei nicht ersetzen.
- [ ] **Step 4:** Tests wie in Step 2. Expected: PASS.
- [ ] **Step 5: Failing system test** `tests/qemu_network.py`, in `tests/test.sh` eintragen:
  - `network="hubport,hubid=0"`: innert 60 s zeigt `ip -4 addr show eth0` `192.168.1.50/24`, `ip route` `default via 192.168.1.1`; nach weiteren 45 s noch immer.
  - Danach im Gast `interface=eth0 ip=10.0.2.15 subnet=255.255.255.0 router=10.0.2.2 /usr/share/udhcpc/default.script bound`: `192.168.1.50` ist weg, `10.0.2.15` da.
  - `network="user"`: Adresse `10.0.2.15`, kein `192.168.1.50`.
  - Vergebene Adresse: im Lauf ohne DHCP die Rückfalladresse entfernen und den Hook mit `ARPING=false` in der Umgebung aufrufen (`arping -D` meldet Konflikt): keine Adresse, `grep 'fallback address in use' /var/log/messages` trifft.
- [ ] **Step 6:** Run `./build.sh run python3 /src/tests/qemu_network.py`. Expected: FAIL.
- [ ] **Step 7: Hook** `50-fallback`: Argument `leasefail|nak` — hat `$interface` keine IPv4-Adresse, `${ARPING:-arping} -D -q -c 2 -I $interface $ADDRESS`; bei Erfolg `ip addr add $ADDRESS/$PREFIX dev $interface label $interface:fb`, Default-Route, `/etc/resolv.conf`; sonst `logger 'fallback address in use'`. Argument `bound|renew` — Adresse mit Label `$interface:fb` entfernen, falls vorhanden.
- [ ] **Step 8:** Voller Lauf. Expected: alle `0 check(s) failed`.
- [ ] **Step 9:** Doku, Commit `network: fall back to a fixed address without DHCP`.

### Task 2: mDNS

**Files:**
- Modify: `configs/ts201_qemu_defconfig` (`BR2_PACKAGE_AVAHI=y`, `BR2_PACKAGE_AVAHI_DAEMON=y`), `web/src/apply.rs`, `tests/qemu_network.py`, `docs/handbuch/Bedienung.md`, `docs/handbuch/Versionen-und-Aktualisieren.md`
- Create: `board/ts201/system-overlay/etc/init.d/S50avahi-daemon`, `board/ts201/system-overlay/etc/avahi/services` (Link auf `/run/ts201/avahi-services`)
- Test: `web/tests/apply.rs`, `tests/qemu_network.py`

**Interfaces:**
- Produces: `run/ts201/avahi-daemon.conf` (`host-name=<hostname>`, `enable-dbus=no`), `run/ts201/avahi-services/{smb,https,ssh}.service`. `ssh.service` nur bei `[ssh] enabled = yes`. `apply_live` startet avahi neu.

- [ ] **Step 1: Failing tests:** `host-name=box` in der Konfiguration; `smb.service` enthält `<type>_smb._tcp</type>` und `<port>445</port>`; mit `enabled = no` fehlt `ssh.service`, auch wenn es vorher da war.
- [ ] **Step 2:** Cargo-Tests. Expected: FAIL.
- [ ] **Step 3: Implement.** Init-Skript: `avahi-daemon -D -f /run/ts201/avahi-daemon.conf`.
- [ ] **Step 4:** Cargo-Tests. Expected: PASS.
- [ ] **Step 5: System test:** Gast mit `capture="/tmp/mdns.pcap"` starten, 15 s warten; die Datei enthält `b"\x05ts201"`, `b"\x04_smb"`, `b"\x04_ssh"`. Danach Hostname `box` anwenden: `b"\x03box"` erscheint. Fallback-Lauf aus Task 1: Ankündigung auch ohne DHCP. `tests/test_image_size.py` bleibt grün, `MemAvailable`-Prüfung in `qemu_health.py` auch.
- [ ] **Step 6:** Voller Lauf, Commit `network: announce the device over mDNS`.

### Task 3: Webdienst und HTTPS

**Files:**
- Create: `web/src/http.rs`, `web/src/ui/mod.rs`, `web/src/ui/html.rs`, `board/ts201/system-overlay/etc/lighttpd/lighttpd.conf`, `board/ts201/system-overlay/etc/init.d/S40tls`, `.../S55web`, `tests/qemu_web.py`, `web/tests/http.rs`, `web/tests/ui.rs`
- Modify: `web/src/main.rs`, `web/src/lib.rs`, `configs/ts201_qemu_defconfig` (`BR2_PACKAGE_LIBOPENSSL_BIN=y`), `tests/qemu.py` (Weiterleitung 443), `tests/test.sh`

**Interfaces:**
- Produces:
  - `http::Request { method: String, path: String, cookie: Option<String>, form: Vec<(String, String)> }`, `Request::field(&self, name: &str) -> &str`
  - `http::Response { status: u16, headers: Vec<(&'static str, String)>, body: String }`
  - `http::read(stream: &mut impl BufRead) -> Result<Request, u16>` (Rumpf höchstens 65536 Bytes, sonst 413)
  - `trait ui::System` — alle Wirkungen auf das Gerät (`hash`, `apply`, `inventory`, `storage_*`, `power`, `set_time`); Tests nutzen eine Attrappe, `serve` die echte.
  - `ui::State::new(config_path, root, Box<dyn System>)`, `ui::handle(&mut State, &Request) -> Response`
  - `html::escape(&str) -> String`, `html::page(title: &str, body: &str) -> String`
  - Kommandozeile: `ts201-web serve`

- [ ] **Step 1: Failing tests:** `read` zerlegt ein POST mit `a=%C3%BC+x` in `("a", "ü x")`; Rumpf über 65536 ergibt 413; `escape("<a b=\"&\">")` ist `&lt;a b=&quot;&amp;&quot;&gt;`; `handle` für `/nichts` ergibt 404.
- [ ] **Step 2:** Cargo-Tests. Expected: FAIL.
- [ ] **Step 3: Implement.** `UnixListener`, ein Thread je Verbindung, `State` hinter `Mutex`. Socket Modus 0660, Gruppe `www-data`. `lighttpd`: nur 443, Port 80 leitet um, `mod_proxy` auf den Socket.
- [ ] **Step 4:** Cargo-Tests. Expected: PASS.
- [ ] **Step 5: System test** `qemu_web.py`: `https://127.0.0.1:4443/` antwortet (Zertifikat nicht prüfen); `http://` leitet um; nach Neustart derselbe Zertifikat-Fingerabdruck; `ps` zeigt `lighttpd` nicht als root.
- [ ] **Step 6:** Voller Lauf, Commit `web: serve HTTPS`.

### Task 4: Anmeldung

**Files:** Create `web/src/ui/auth.rs`; Modify `web/src/ui/mod.rs`; Test `web/tests/ui.rs`, `tests/qemu_web.py`

**Interfaces:**
- Produces: `GET|POST /setup`, `GET|POST /login`, `POST /logout`; Sitzungs-Cookie `session` (`HttpOnly; Secure; SameSite=Strict`, 30 min ohne Aktivität); verstecktes Feld `csrf` in jedem Formular; alle anderen Seiten verlangen Sitzung, jedes POST verlangt `csrf`.

- [ ] **Step 1: Failing tests:** ohne Passwortdatei leitet jede Seite auf `/setup`; Passwort unter 8 Zeichen wird abgelehnt; `/setup` bei vorhandenem Passwort ergibt 403; falsches Passwort gibt keine Sitzung; POST ohne oder mit falschem `csrf` ergibt 403 und ruft nichts in `System` auf; abgelaufene Sitzung leitet auf `/login`.
- [ ] **Step 2–4:** rot, umsetzen (Zufall aus `/dev/urandom`, 2 s Pause nach Fehlversuch ohne den Mutex zu halten), grün.
- [ ] **Step 5:** `qemu_web.py`: Passwort setzen, abmelden, anmelden; nach Neustart gilt das Passwort. Passwort vergessen: `rm /config/web/password` per SSH, in `Bedienung.md` beschreiben.
- [ ] **Step 6:** Voller Lauf, Commit `web: login`.

### Task 5: Netzwerkseite

**Files:** Create `web/src/ui/network.rs`; Modify `web/src/ui/mod.rs`, `board/ts201/system-overlay/etc/init.d/S35apply`, `docs/handbuch/Bedienung.md`; Test `web/tests/ui.rs`, `tests/qemu_web.py`

**Interfaces:**
- Consumes: `Network`, `Address`, `default_address`, `ui::State`, `System::apply`
- Produces: `GET|POST /network` (Felder `hostname`, `mode`, `address` als `a.b.c.d/n`, `gateway`, `dns`; bei `dhcp` beschriftet als Rückfalladresse), `POST /network/confirm`

- [ ] **Step 1: Failing tests:** Seite zeigt Vorgaben (`ts201`, `dhcp`, `192.168.1.50/24`); ungültige Adresse zeigt die Meldung von `config::parse`, Datei unverändert; gültige Änderung schreibt `ts201.conf` und `ts201.conf.previous` und ruft `apply`; ohne Bestätigung stellt `State::tick(now + 90 s)` die alte Datei wieder her und ruft `apply`; mit Bestätigung verschwindet `.previous` und `.good` ist neu; zweite Änderung vor Bestätigung behält die älteste `.previous`; reine Hostname-Änderung braucht keine Bestätigung.
- [ ] **Step 2–4:** rot, umsetzen (ein Thread ruft `tick` jede Sekunde; `S35apply start` kopiert vorhandene `.previous` über `ts201.conf`), grün.
- [ ] **Step 5:** `qemu_web.py`: feste Adresse `10.0.2.15/24` setzen und bestätigen; zweite Änderung auf `10.9.9.9/24` nicht bestätigen: nach 120 s wieder erreichbar. Gleicher Fall mit Neustart statt Warten.
- [ ] **Step 6:** Voller Lauf, Commit `web: network settings`.

### Task 6: Benutzer und Freigaben

**Files:** Create `web/src/ui/shares.rs`; Modify `web/src/ui/mod.rs`; Test `web/tests/ui.rs`, `tests/qemu_web.py`

**Interfaces:**
- Consumes: `config::{User, Share}`, `System::apply`
- Produces: `/users` (anlegen, Passwort setzen, löschen), `/shares` (anlegen, ändern, löschen; Volume, je Benutzer `-`, `ro`, `rw`); `System::set_password(user: &str, password: &str)` (Logik aus `passwd_command` nach `apply.rs` verschieben).

- [ ] **Step 1: Failing tests:** neuer Benutzer bekommt die kleinste freie `uid` ab 1000; Passwort steht nie in `ts201.conf` und nie in einer Seite; gesperrter Name (`root`) wird mit Meldung abgelehnt; Löschen eines Benutzers entfernt ihn aus allen `rw`/`ro`; Löschen einer Freigabe lässt die Dateien.
- [ ] **Step 2–4:** rot, umsetzen, grün.
- [ ] **Step 5:** `qemu_web.py`: Benutzer und Freigabe über HTTPS anlegen, dann mit `smbclient` schreiben und lesen.
- [ ] **Step 6:** Voller Lauf, Commit `web: users and shares`.

### Task 7: Platten und Status

**Files:** Create `web/src/ui/storage.rs`; Modify `web/src/ui/mod.rs`; Test `web/tests/ui.rs`, `tests/qemu_web.py`

**Interfaces:**
- Consumes: `storage::{Inventory, Mode, Health, Smart, create, replace, destroy, list, disk_health}`
- Produces: `/storage` (Platten, Volumes, Zustand, SMART, Belegung), `POST /storage/{create,replace,destroy}`

- [ ] **Step 1: Failing tests:** jede löschende Aktion führt zuerst auf eine Bestätigungsseite, die die Platten mit Modell und Grösse nennt; erst mit Feld `confirm` = `LÖSCHEN` wird `System` aufgerufen; dieselbe Bestätigung ein zweites Mal abgeschickt ergibt 409 (Einmal-Marke); Fehler aus `storage` erscheinen als Meldung; Modellname mit `<` ist maskiert; `incomplete` bietet nur `destroy`.
- [ ] **Step 2–4:** rot, umsetzen (lange Vorgänge ausserhalb des Mutex, zweiter Vorgang währenddessen ergibt 409), grün.
- [ ] **Step 5:** `qemu_web.py` mit zwei leeren Platten: RAID 1 anlegen, Status `clean` abwarten, löschen.
- [ ] **Step 6:** Voller Lauf, Commit `web: disks`.

### Task 8: SSH, Zeit, Neustart, Dokumentation

**Files:** Create `web/src/ui/system.rs`; Modify `web/src/config.rs`, `web/src/apply.rs`, `web/src/ui/mod.rs`, `docs/konfiguration.md`, `docs/handbuch/{Bedienung,Aufbau,Tests,README}.md`, `README.md`; Test `web/tests/{config,apply,ui}.rs`, `tests/qemu_web.py`

**Interfaces:**
- Produces: `Config.ntp: Vec<String>` (`[time] server = …`, Vorgabe `pool.ntp.org`); `run/ts201/ntp.conf`; `/system` (SSH ein/aus, Schlüssel, NTP-Server, Uhrzeit, Passwort ändern, Neustart, Herunterfahren)

- [ ] **Step 1: Failing tests:** `[time]` lässt sich lesen und zurückschreiben; Servername mit Leerzeichen oder `;` im Einzelwert wird abgelehnt; SSH-Schlüssel ohne `ssh-ed25519`/`ssh-rsa` wird abgelehnt; Neustart verlangt Bestätigung; Passwortwechsel verlangt das alte und beendet andere Sitzungen.
- [ ] **Step 2–4:** rot, umsetzen (`busybox ntpd`, RTC nach dem Stellen mit `hwclock -w`), grün.
- [ ] **Step 5:** `qemu_web.py`: Schlüssel hinterlegen und per SSH anmelden; Neustart über die Oberfläche beendet den Gast.
- [ ] **Step 6:** Doku auf Stand (Oberfläche, `https://ts201.local`, Zertifikatswarnung, Rückfalladresse). Voller Lauf, Commit `web: system settings and documentation`.
