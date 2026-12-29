#!/usr/bin/env python3
"""A failed disk is reported, and all services fit into 128 MB of RAM."""
import subprocess
import sys
import threading
from pathlib import Path

import pexpect

from qemu import IMAGES, Checks, Guest, blank
from qemu_services import FORWARD, smb, write_config

ROOT = f"{IMAGES}/rootfs.squashfs"
MINIMUM_KB = 40000
TRANSFER_MB = 200
CONFIG = """[user anna]
uid = 1000
[share photos]
rw = anna
"""


def status(checks: Checks, guest: Guest, expected: int, pattern: str) -> None:
    code, output = guest.run("ts201-web storage status 2>&1")
    checks.check(f"storage status -> exit {expected}, {pattern!r}",
                 code == expected and pattern in output, output)


def available(guest: Guest) -> int:
    return int(guest.run("awk '/MemAvailable/ {print $2}' /proc/meminfo")[1])


def transfer(checks: Checks, guest: Guest) -> None:
    """Write and read back a large file, watching the free memory."""
    source = Path("/tmp/large")
    with source.open("wb") as large:
        large.truncate(TRANSFER_MB * 1024 * 1024)
    for name, command in (("write", f"put {source} large"),
                          ("read", "get large /tmp/back")):
        result = []
        client = threading.Thread(
            # The emulated disks stall a large write for many seconds; this
            # test measures memory, not speed.
            target=lambda: result.append(
                smb("photos", "anna", "geheim", command, patience=600)))
        client.start()
        lowest = available(guest)
        while client.is_alive():
            lowest = min(lowest, available(guest))
            client.join(1)
        done = result[0] if result else "no result"
        if not done.startswith("rc=0"):
            done += "\n" + guest.run("dmesg | tail -15; cat /proc/mdstat")[1]
        checks.check(f"{name} {TRANSFER_MB} MiB over SMB", done.startswith("rc=0"), done)
        checks.check(f"{name}: MemAvailable stays above {MINIMUM_KB} kB",
                     lowest > MINIMUM_KB, lowest)
    checks.expect(guest, "dmesg | grep -ciE 'out of memory|oom-kill'", r"^0$")


def main() -> int:
    checks = Checks()
    config = blank("/tmp/config.img", 64)
    subprocess.run(["/output/host/sbin/mkfs.ext4", "-q", "-F", "-L",
                    "ts201-config", config], check=True)
    disks = [ROOT, config, blank("/tmp/one.img", 2048), blank("/tmp/two.img", 2048)]
    try:
        with Guest(disks, snapshot=False, forward=FORWARD) as guest:
            code, output = guest.run(
                "ts201-web storage create --mode raid1 --erase sdc sdd 2>&1")
            checks.check("mirror created", code == 0, output)
            write_config(checks, guest, CONFIG)
            code, output = guest.run(
                "ts201-web apply 2>&1 && echo geheim | ts201-web passwd anna 2>&1")
            checks.check("share set up", code == 0, output)
            checks.expect(guest, "pidof mdadm > /dev/null && echo monitoring",
                          r"^monitoring$")
            code, output = guest.run(
                "i=0; while grep -q 'resync\\|recovery' /proc/mdstat && [ $i -lt 250 ]; do "
                "i=$((i+1)); sleep 1; done; cat /proc/mdstat")
            checks.check("mirror is in sync", "[UU]" in output, output)
            status(checks, guest, 0, "vol1 clean")
            status(checks, guest, 0, "sdc passed")
            transfer(checks, guest)

            code, output = guest.run(
                "mdadm /dev/md1 --fail /dev/sdd1 2>&1; cat /proc/mdstat")
            checks.check("disk marked as failed", "(F)" in output, output)
            status(checks, guest, 1, "vol1 degraded")
            code, output = guest.run(
                "i=0; until grep -q 'Fail.*/dev/md1' /var/log/messages; do "
                "i=$((i+1)); [ $i -lt 70 ] || break; sleep 1; done; "
                "grep /dev/md1 /var/log/messages")
            checks.check("failure reaches the system log", "Fail" in output, output)
            guest.shutdown()
    except (pexpect.TIMEOUT, pexpect.EOF, subprocess.TimeoutExpired) as error:
        checks.check("guest answers", False, type(error).__name__)
    return checks.result()


if __name__ == "__main__":
    sys.exit(main())
