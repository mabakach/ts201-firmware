#!/usr/bin/env python3
"""Boot the built image in QEMU and check it from the serial console."""
import subprocess
import sys
import tempfile
from pathlib import Path

import pexpect

from qemu import IMAGES, Checks, Guest

# (command, regex the output must match). Later tasks only append here.
CHECKS: list[tuple[str, str]] = [
    ("uname -r", r"^6\.18\.71"),
    ("uname -m", r"^ppc$"),
    ("grep -m1 '^cpu' /proc/cpuinfo", r"750"),
    ("awk '/MemTotal/ {print ($2 < 131072)}' /proc/meminfo", r"^1$"),
    ("mdadm --version 2>&1", r"mdadm - v"),
    ("ksmbd.mountd --version 2>&1", r"ksmbd-tools version"),
    ("command -v exportfs || echo none", r"^none$"),
    ("lighttpd -v", r"lighttpd/1\.4.*ssl"),
    ("command -v dropbear", r"dropbear$"),
    ("smartctl --version", r"smartctl \d"),
    ("grep -cw nfsd /proc/filesystems", r"^0$"),
    ("cat /proc/mdstat", r"Personalities :.*\[raid1\]"),
    ("test -d /sys/class/ksmbd-control && echo present", r"^present$"),
    ("ts201-web --version", r"^ts201-web 0\.1\.0$"),
]

def check_ssh(guest: Guest, checks: Checks) -> None:
    """Check key-only SSH login."""
    with tempfile.TemporaryDirectory() as directory:
        key = Path(directory, "key")
        subprocess.run(["ssh-keygen", "-q", "-t", "ed25519", "-N", "",
                        "-f", str(key)], check=True)
        public = key.with_suffix(".pub").read_text().strip()
        # A throwaway key, placed at run time: the image holds none.
        guest.run("mkdir -p /root/.ssh && chmod 700 /root/.ssh && "
            f"echo '{public}' > /root/.ssh/authorized_keys")

        login = guest.ssh("-i", str(key), command="uname -m")
        checks.check("ssh with key ->", login.stdout.strip() == "ppc",
                     login.stdout.strip() or login.stderr.strip())

        denied = guest.ssh("-o", "PubkeyAuthentication=no", command="true")
        checks.check(f"ssh without key (rc={denied.returncode}) ->",
                     denied.returncode != 0
                     and "Permission denied (publickey)." in denied.stderr,
                     denied.stderr.strip())


def main() -> int:
    checks = Checks()
    try:
        # The ext2 image, writable: the SSH check stores a throwaway key.
        with Guest([f"{IMAGES}/rootfs.ext2"], append="rw") as guest:
            for cmd, pattern in CHECKS:
                checks.expect(guest, cmd, pattern)
            check_ssh(guest, checks)
    except (pexpect.TIMEOUT, pexpect.EOF, subprocess.TimeoutExpired) as error:
        checks.check("guest answers", False, type(error).__name__)
    return checks.result()


if __name__ == "__main__":
    sys.exit(main())
