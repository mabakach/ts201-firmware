#!/usr/bin/env python3
"""The system runs from a read-only SquashFS and keeps settings in /config."""
import subprocess
import sys

import pexpect

from qemu import IMAGES, Checks, Guest, blank

# field 3 of /proc/mounts for a mount point
FSTYPE = "awk '$2==\"%s\" {t=$3} END {print t}' /proc/mounts"


def main() -> int:
    checks = Checks()
    root = f"{IMAGES}/rootfs.squashfs"
    config = blank("/tmp/config.img", 64)
    subprocess.run(["/output/host/sbin/mkfs.ext4", "-q", "-F", "-L",
                    "ts201-config", config], check=True)
    try:
        with Guest([root, config], snapshot=False) as guest:
            checks.expect(guest, FSTYPE % "/", r"^squashfs$")
            checks.expect(guest, "touch /probe 2>&1", r"Read-only file system")
            checks.expect(guest, FSTYPE % "/config", r"^ext4$")
            checks.expect(guest, FSTYPE % "/run", r"^tmpfs$")
            checks.expect(guest, "echo kept > /config/probe && echo ok", r"^ok$")
            guest.shutdown()
        with Guest([root, config], snapshot=False) as guest:
            checks.expect(guest, "cat /config/probe", r"^kept$")
            guest.shutdown()
        with Guest([root]) as guest:
            checks.expect(guest, FSTYPE % "/config", r"^tmpfs$")
            checks.check("missing /config is reported on the console",
                         "no configuration storage" in guest.boot_log)
    except (pexpect.TIMEOUT, pexpect.EOF) as error:
        checks.check("guest answers", False, type(error).__name__)
    return checks.result()


if __name__ == "__main__":
    sys.exit(main())
