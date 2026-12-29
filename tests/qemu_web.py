#!/usr/bin/env python3
"""The web interface of the booted system, from outside."""
import ssl
import subprocess
import sys
import urllib.error
import urllib.request

import pexpect

from qemu import IMAGES, Checks, Guest, blank

ROOT = f"{IMAGES}/rootfs.squashfs"
MKFS = "/output/host/sbin/mkfs.ext4"
HTTPS, HTTP = 4443, 8080
FORWARD = (f"hostfwd=tcp:127.0.0.1:{HTTPS}-:443", f"hostfwd=tcp:127.0.0.1:{HTTP}-:80")


class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, *args) -> None:
        return None


def fetch(url: str) -> tuple[int, dict, str]:
    """Status, headers and body; the certificate is self signed."""
    context = ssl.create_default_context()
    context.check_hostname = False
    context.verify_mode = ssl.CERT_NONE
    opener = urllib.request.build_opener(
        urllib.request.HTTPSHandler(context=context), NoRedirect)
    try:
        with opener.open(url, timeout=60) as response:
            return response.status, dict(response.headers), response.read().decode()
    except urllib.error.HTTPError as error:
        return error.code, dict(error.headers), error.read().decode()
    except OSError as error:
        return 0, {}, str(error)


def certificate() -> str:
    try:
        return ssl.get_server_certificate(("127.0.0.1", HTTPS), timeout=60)
    except OSError as error:
        return f"no certificate: {error}"


def main() -> int:
    checks = Checks()
    config = blank("/tmp/config.img", 64)
    subprocess.run([MKFS, "-q", "-F", "-L", "ts201-config", config], check=True)
    disks = [ROOT, config]
    try:
        with Guest(disks, snapshot=False, forward=FORWARD) as guest:
            status, _, body = fetch(f"https://127.0.0.1:{HTTPS}/")
            checks.check("HTTPS answers", status == 200 and "ts201" in body, (status, body))
            status, headers, _ = fetch(f"http://127.0.0.1:{HTTP}/x")
            checks.check("HTTP redirects to HTTPS",
                         status in (301, 302)
                         and headers.get("Location", "").startswith("https://")
                         and headers.get("Location", "").endswith("/x"),
                         (status, headers))
            first = certificate()
            checks.expect(guest, "ps | grep '[l]ighttpd -f'", r"^ *\d+ www-data ")
            checks.expect(guest, "ls -ld /config/tls/key.pem", r"^-rw------- ")
            guest.shutdown()
        with Guest(disks, snapshot=False, forward=FORWARD) as guest:
            second = certificate()
            checks.check("the certificate is kept", first == second and "BEGIN" in first,
                         second[:80])
    except (pexpect.TIMEOUT, pexpect.EOF) as error:
        checks.check("guest answers", False, type(error).__name__)
    return checks.result()


if __name__ == "__main__":
    sys.exit(main())
