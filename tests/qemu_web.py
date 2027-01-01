#!/usr/bin/env python3
"""The web interface of the booted system, from outside."""
import re
import ssl
import subprocess
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
import tempfile
from pathlib import Path

import pexpect

from qemu import IMAGES, Checks, Guest, blank

ROOT = f"{IMAGES}/rootfs.squashfs"
MKFS = "/output/host/sbin/mkfs.ext4"
HTTPS, HTTP = 4443, 8080
SMB = 4450
FORWARD = (f"hostfwd=tcp:127.0.0.1:{HTTPS}-:443", f"hostfwd=tcp:127.0.0.1:{HTTP}-:80",
           f"hostfwd=tcp:127.0.0.1:{SMB}-:445")


class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, *args) -> None:
        return None


def fetch(url: str, data: bytes | None = None,
          headers: dict | None = None) -> tuple[int, dict, str]:
    """Status, headers and body; the certificate is self signed."""
    context = ssl.create_default_context()
    context.check_hostname = False
    context.verify_mode = ssl.CERT_NONE
    opener = urllib.request.build_opener(
        urllib.request.HTTPSHandler(context=context), NoRedirect)
    try:
        request = urllib.request.Request(url, data=data, headers=headers or {})
        with opener.open(request, timeout=60) as response:
            return response.status, dict(response.headers), response.read().decode()
    except urllib.error.HTTPError as error:
        return error.code, dict(error.headers), error.read().decode()
    except OSError as error:
        return 0, {}, str(error)


class Browser:
    """Keeps the session cookie and the form token."""

    def __init__(self) -> None:
        self.language = "de"
        self.cookie = ""
        self.csrf = ""

    def open(self, path: str, fields: dict | None = None) -> tuple[int, str, str]:
        """Status, redirect target and body. With fields, a form is sent."""
        data = None
        if fields is not None:
            data = urllib.parse.urlencode({"csrf": self.csrf, **fields}).encode()
        sent = {"Accept-Language": self.language}
        if self.cookie:
            sent["Cookie"] = self.cookie
        status, headers, body = fetch(f"https://127.0.0.1:{HTTPS}{path}", data, sent)
        # A page whose disks are still being asked loads itself again.
        for _ in range(30):
            if fields is not None or "Refresh" not in headers:
                break
            time.sleep(int(headers["Refresh"]))
            status, headers, body = fetch(f"https://127.0.0.1:{HTTPS}{path}", data, sent)
        # A change that takes long is followed until it is applied, and from
        # there back to the page it was made on.
        followed = False
        while fields is not None and "url=/applying" in headers.get("Refresh", ""):
            followed = True
            time.sleep(2)
            status, headers, body = fetch(f"https://127.0.0.1:{HTTPS}/applying", None, sent)
        back = re.search(r'<p>Gespeichert\.</p>[\s\S]*?<a href="([^"]*)"', body)
        if followed and back:
            saved = body
            status, headers, page = fetch(f"https://127.0.0.1:{HTTPS}{back.group(1)}", None, sent)
            body = saved + page
        if "Set-Cookie" in headers:
            self.cookie = headers["Set-Cookie"].split(";")[0]
        token = re.search(r'name="csrf" value="([^"]*)"', body)
        if token:
            self.csrf = token.group(1)
        return status, headers.get("Location", ""), body


PASSWORD = "geheim123"


def login_checks(checks: Checks, guest: Guest) -> None:
    browser = Browser()
    status, target, _ = browser.open("/")
    checks.check("first visit leads to the setup", (status, target) == (303, "/setup"),
                 (status, target))
    browser.open("/setup")
    status, target, body = browser.open("/setup", {"password": PASSWORD, "repeat": PASSWORD})
    checks.check("the password is set", (status, target) == (303, "/"), (status, body))
    status, _, body = browser.open("/")
    checks.check("and logs in", status == 200 and "Abmelden" in body, (status, body))
    browser.language = "en"
    body = browser.open("/")[2]
    checks.check("an English browser reads English", "Log out" in body and "<!--" not in body, body)
    browser.language = "de"
    checks.check("the footer names the image", re.search(r"<footer><span>Version \d+\.\d+\.\d+", body) is not None, body)
    status, _, body = browser.open("/info")
    for part in ("<td>Linux-Kernel</td><td data-label=\"Version\">6.18.71</td>", "<td>Buildroot</td>", "<td>BusyBox</td>",
                 "<td>Dropbear</td>", "<td>OpenSSL</td>", "github.com/mabakach/ts201-firmware"):
        checks.check(f"info names {part}", part in body, (status, body))
    checks.check("info knows version and build time",
                 "unbekannt" not in body and re.search(r"\d{4}-\d\d-\d\d \d\d:\d\d UTC", body) is not None,
                 (status, body))
    checks.expect(guest, "cat /config/web/password", r"^\$6\$")
    checks.expect(guest, "ls -ld /config/web/password", r"^-rw------- ")
    status, target, _ = browser.open("/logout", {})
    checks.check("logout", (status, target) == (303, "/login"), (status, target))
    login(checks, browser, "wrong-password", 403)
    time.sleep(3)
    login(checks, browser, PASSWORD, 303)


def login(checks: Checks, browser: Browser, password: str, expected: int) -> None:
    browser.open("/login")
    status, _, body = browser.open("/login", {"password": password})
    checks.check(f"login with {password!r} -> {expected}", status == expected, (status, body))


STATIC = {"hostname": "ts201", "mode": "static", "address": "10.0.2.15/24",
          "gateway": "10.0.2.2", "dns": "10.0.2.3"}
AWAY = {**STATIC, "address": "10.9.9.9/24", "gateway": "10.9.9.1"}


def change(checks: Checks, browser: Browser, values: dict) -> None:
    browser.open("/network")
    status, _, body = browser.open("/network", values)
    checks.check(f"address {values['address']} is taken", status == 200
                 and "/network/confirm" in body, (status, body))


def reachable(browser: Browser, patience: int) -> int:
    """The status of the network page, once it answers again."""
    deadline = time.monotonic() + patience
    while True:
        status = fetch(f"https://127.0.0.1:{HTTPS}/login")[0]
        if status or time.monotonic() > deadline:
            return status
        time.sleep(5)


def network_checks(checks: Checks, guest: Guest) -> None:
    browser = Browser()
    login(checks, browser, PASSWORD, 303)
    change(checks, browser, STATIC)
    time.sleep(8)
    browser.open("/network")
    status, target, _ = browser.open("/network/confirm", {})
    checks.check("the fixed address is confirmed", (status, target) == (303, "/network"),
                 (status, target))
    checks.expect(guest, "grep -c 'iface eth0 inet static' /run/ts201/interfaces", r"^1$")
    checks.expect(guest, "ls /config/ts201.conf*", r"ts201\.conf\.good")

    change(checks, browser, AWAY)
    time.sleep(10)
    checks.expect(guest, "ip -4 addr show eth0", r"inet 10\.9\.9\.9/24")
    checks.check("without confirmation it is reachable again", reachable(browser, 150) != 0)
    checks.expect(guest, "ip -4 addr show eth0", r"inet 10\.0\.2\.15/24")
    checks.expect(guest, "ls /config/ts201.conf* | grep -c previous", r"^0$")

    change(checks, browser, AWAY)
    time.sleep(10)


def smb(command: str) -> str:
    done = subprocess.run(
        ["smbclient", "//127.0.0.1/photos", "-p", str(SMB), "-t", "60",
         "-U", "anna%geheim-anna", "-c", command],
        cwd="/tmp", capture_output=True, text=True, timeout=180)
    return f"rc={done.returncode} {done.stdout}{done.stderr}".strip()


def share_checks(checks: Checks, guest: Guest) -> None:
    status, output = guest.run("ts201-web storage create --mode single --erase sdc 2>&1")
    checks.check("volume created", status == 0, output)
    browser = Browser()
    login(checks, browser, PASSWORD, 303)
    browser.open("/users")
    status, _, body = browser.open(
        "/users/add", {"name": "anna", "password": "geheim-anna", "repeat": "geheim-anna"})
    checks.check("user added", status == 200 and "anna" in body, (status, body))
    browser.open("/shares")
    status, _, body = browser.open(
        "/shares/save", {"name": "photos", "volume": "1", "user_anna": "rw"})
    checks.check("share added", status == 200 and "photos" in body, (status, body))
    with open("/tmp/f", "w") as file:
        file.write("from the test\n")
    # The SMB server was just restarted and takes a moment to listen again.
    deadline = time.monotonic() + 30
    done = smb("put f; get f got")
    while "CONNECTION_RESET" in done and time.monotonic() < deadline:
        time.sleep(2)
        done = smb("put f; get f got")
    checks.check("anna writes and reads over SMB", done.startswith("rc=0"), done)

    # The same rights through a group instead of her own name.
    browser.open("/groups/new")
    status, _, body = browser.open("/groups/save", {"name": "family", "new": "yes", "member_anna": "on"})
    checks.check("group added", status == 200 and "family" in body, (status, body))
    browser.open("/shares/edit/photos")
    status, _, body = browser.open(
        "/shares/save", {"name": "photos", "volume": "1", "group_family": "rw"})
    checks.check("share given to the group", status == 200 and "@family" in body, (status, body))
    checks.expect(guest, "grep '^family:' /etc/group", r"^family:x:60001:anna$")
    deadline = time.monotonic() + 30
    done = smb("put f; get f got")
    while "CONNECTION_RESET" in done and time.monotonic() < deadline:
        time.sleep(2)
        done = smb("put f; get f got")
    checks.check("anna writes and reads as a member of the group", done.startswith("rc=0"), done)


def confirmed(browser: Browser, path: str, fields: dict) -> int:
    """Send a destroying action and type the word; the status of the answer."""
    browser.open("/storage")
    body = browser.open(path, fields)[2]
    once = re.search(r'name="once" value="([^"]*)"', body)
    if not once:
        print(body)
        return 0
    return browser.open(path, {"once": once.group(1), "confirm": "LÖSCHEN"})[0]


def finished(browser: Browser, pattern: str, patience: int) -> tuple[bool, str]:
    """Wait until no action runs and the page matches."""
    deadline = time.monotonic() + patience
    while True:
        body = browser.open("/storage")[2]
        if "läuft" not in body and re.search(pattern, body):
            return True, ""
        if time.monotonic() > deadline:
            return False, body
        time.sleep(5)


def storage_checks(checks: Checks, guest: Guest) -> None:
    browser = Browser()
    login(checks, browser, PASSWORD, 303)
    status, _, body = browser.open("/storage/disk/sdc")
    checks.check("a disk shows its SMART values",
                 status == 200 and "Alle Attribute" in body and "Seriennummer" in body, (status, body))
    status = confirmed(browser, "/storage/destroy", {"volume": "1"})
    checks.check("destroy is confirmed", status == 303, status)
    checks.check("the volume is gone", *finished(browser, "Keine Volumes", 180))
    status = confirmed(browser, "/storage/create",
                       {"mode": "raid1", "disk_sdc": "on", "disk_sdd": "on"})
    checks.check("create is confirmed", status == 303, status)
    checks.check("the mirror becomes clean", *finished(browser, "raid1, in Ordnung", 900))
    checks.expect(guest, "grep ' /data/vol1 ' /proc/mounts", r"^/dev/md1 ")
    status = confirmed(browser, "/storage/destroy", {"volume": "1"})
    checks.check("the mirror is destroyed", status == 303, status)
    checks.check("no volume is left", *finished(browser, "Keine Volumes", 180))


def system_checks(checks: Checks, guest: Guest) -> None:
    """Ends the guest: the last thing is a restart from the page."""
    browser = Browser()
    login(checks, browser, PASSWORD, 303)
    checks.expect(guest, "ps | grep '[n]tpd'", r"-p pool\.ntp\.org")
    with tempfile.TemporaryDirectory() as directory:
        key = Path(directory, "key")
        subprocess.run(["ssh-keygen", "-q", "-t", "ed25519", "-N", "", "-f", str(key)],
                       check=True)
        browser.open("/system")
        status, _, body = browser.open(
            "/system/ssh", {"enabled": "on", "keys": key.with_suffix(".pub").read_text()})
        checks.check("key stored", status == 200 and "Gespeichert" in body, (status, body))
        time.sleep(3)
        done = guest.ssh("-i", str(key), command="echo in")
        checks.check("the key from the page may log in", done.stdout.strip() == "in",
                     done.stderr)
    browser.open("/system")
    status, _, body = browser.open("/system/time",
                                   {"zone": "Europe/Zurich", "servers": "pool.ntp.org"})
    checks.check("time zone chosen", status == 200 and re.search(r" CES?T</p>", body) is not None,
                 (status, body))
    checks.expect(guest, "date +%Z", r"^CES?T$")
    # A kernel line comes through a klogd that started before the zone was set:
    # syslogd stamps it, in the zone of now.
    checks.expect(guest, "echo zone-test >/dev/kmsg; sleep 2; grep zone-test /var/log/messages | tail -n1; "
                  "date '+%b %e %H:'", r"(?m)^(\w{3} [ \d]\d \d\d:).*zone-test[\s\S]*^\1")
    browser.open("/system")
    status, _, body = browser.open("/system/clock", {"time": "2031-02-03 04:05"})
    checks.check("clock set", status == 200 and "2031-02-03 04:0" in body, (status, body))
    # By hand is local time: 04:05 in Zurich is 03:05 UTC.
    checks.expect(guest, "date -u '+%Y %H'", r"^2031 03$")
    # A clock that jumps, here or by NTP on a device with an unset clock, must
    # not stop the web server: lighttpd restarts itself then, and as www-data
    # it cannot come back.
    time.sleep(10)
    status, _, body = browser.open("/system")
    checks.check("the page is still there after the clock jumped", status == 200,
                 (status, body))
    browser.open("/system")
    status = browser.open("/system/power", {"action": "reboot", "sure": "yes"})[0]
    checks.check("restart from the page", status == 200, status)
    guest.expect(pexpect.EOF)


def certificate() -> str:
    try:
        return ssl.get_server_certificate(("127.0.0.1", HTTPS), timeout=60)
    except OSError as error:
        return f"no certificate: {error}"


def main() -> int:
    checks = Checks()
    config = blank("/tmp/config.img", 64)
    subprocess.run([MKFS, "-q", "-F", "-L", "ts201-config", config], check=True)
    disks = [ROOT, config, blank("/tmp/data.img", 2048),
             blank("/tmp/more.img", 2048)]
    try:
        with Guest(disks, snapshot=False, forward=FORWARD) as guest:
            status, _, body = fetch(f"https://127.0.0.1:{HTTPS}/")
            checks.check("HTTPS answers", status in (200, 303), (status, body))
            status, headers, _ = fetch(f"http://127.0.0.1:{HTTP}/x")
            checks.check("HTTP redirects to HTTPS",
                         status in (301, 302)
                         and headers.get("Location", "").startswith("https://")
                         and headers.get("Location", "").endswith("/x"),
                         (status, headers))
            first = certificate()
            checks.expect(guest, "ps | grep '[l]ighttpd -f'", r"^ *\d+ www-data ")
            checks.expect(guest, "ls -ld /config/tls/key.pem", r"^-rw------- ")
            login_checks(checks, guest)
            share_checks(checks, guest)
            storage_checks(checks, guest)
            network_checks(checks, guest)
            guest.shutdown()
        with Guest(disks, snapshot=False, forward=FORWARD) as guest:
            second = certificate()
            checks.check("the certificate is kept", first == second and "BEGIN" in first,
                         second[:80])
            login(checks, Browser(), PASSWORD, 303)
            checks.expect(guest, "ip -4 addr show eth0", r"inet 10\.0\.2\.15/24")
            checks.expect(guest, "ls /config/ts201.conf* | grep -c previous", r"^0$")
            system_checks(checks, guest)
    except (pexpect.TIMEOUT, pexpect.EOF) as error:
        checks.check("guest answers", False, type(error).__name__)
    return checks.result()


if __name__ == "__main__":
    sys.exit(main())
