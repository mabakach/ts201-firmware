#!/usr/bin/env python3
"""SSH host key and authorized keys survive a reboot."""
import subprocess
import sys
import tempfile
from pathlib import Path

import pexpect

from qemu import IMAGES, SSH_PORT, Checks, Guest, blank


def host_key() -> str:
    scan = subprocess.run(
        ["ssh-keyscan", "-p", str(SSH_PORT), "-t", "ed25519", "127.0.0.1"],
        capture_output=True, text=True, timeout=120)
    return scan.stdout.strip()


def main() -> int:
    checks = Checks()
    root = f"{IMAGES}/rootfs.squashfs"
    config = blank("/tmp/config.img", 64)
    subprocess.run(["/output/host/sbin/mkfs.ext4", "-q", "-F", "-L",
                    "ts201-config", config], check=True)
    with tempfile.TemporaryDirectory() as directory:
        key = Path(directory, "key")
        subprocess.run(["ssh-keygen", "-q", "-t", "ed25519", "-N", "",
                        "-f", str(key)], check=True)
        public = key.with_suffix(".pub").read_text().strip()
        try:
            with Guest([root, config], snapshot=False) as guest:
                before = host_key()
                checks.check("host key offered", "ssh-ed25519" in before, before)
                checks.expect(
                    guest, f"echo '{public}' > /config/ssh/authorized_keys && echo ok",
                    r"^ok$")
                guest.shutdown()
            with Guest([root, config], snapshot=False) as guest:
                after = host_key()
                checks.check("host key unchanged after reboot",
                             bool(after) and after == before, after)
                login = guest.ssh("-i", str(key), command="uname -m")
                checks.check("stored key may log in",
                             login.stdout.strip() == "ppc",
                             login.stderr.strip())
                denied = guest.ssh("-o", "PubkeyAuthentication=no",
                                   command="true")
                checks.check("no password login",
                             "Permission denied (publickey)." in denied.stderr,
                             denied.stderr.strip())
                guest.shutdown()
        except (pexpect.TIMEOUT, pexpect.EOF, subprocess.TimeoutExpired) as error:
            checks.check("guest answers", False, type(error).__name__)
    return checks.result()


if __name__ == "__main__":
    sys.exit(main())
