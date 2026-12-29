#!/usr/bin/env python3
"""ts201-web storage on two empty disks, and one with foreign data."""
import subprocess
import sys

import pexpect

from qemu import IMAGES, Checks, Guest, blank

ROOT = f"{IMAGES}/rootfs.squashfs"
MKFS = "/output/host/sbin/mkfs.ext4"
STORAGE = "ts201-web storage"
GROW = 2048  # MiB


def ext4(path: str, label: str, megabytes: int) -> str:
    blank(path, megabytes)
    subprocess.run([MKFS, "-q", "-F", "-L", label, path], check=True)
    return path


def status(checks: Checks, guest: Guest, cmd: str, expected: int) -> None:
    code, output = guest.run(f"{cmd} 2>&1")
    checks.check(f"{cmd} -> exit {expected}", code == expected, output)


def wait_clean(checks: Checks, guest: Guest, volume: int) -> None:
    code, output = guest.run(
        f"i=0; until {STORAGE} list | grep -q '^vol{volume} .* clean'; do "
        "i=$((i+1)); [ $i -lt 250 ] || break; sleep 1; done; "
        f"{STORAGE} list")
    checks.check(f"vol{volume} becomes clean",
                 f"vol{volume} raid1" in output and "clean" in output, output)


def main() -> int:
    checks = Checks()
    config = ext4("/tmp/config.img", "ts201-config", 64)
    one = blank("/tmp/one.img", GROW)
    two = blank("/tmp/two.img", GROW)
    spare = blank("/tmp/spare.img", GROW)
    disks = [ROOT, config, one, two]
    try:
        with Guest(disks, snapshot=False) as guest:
            status(checks, guest, f"{STORAGE} create --mode raid1 sdc sdd", 2)
            checks.expect(guest, "grep -c 'sd[cd][0-9]' /proc/partitions", r"^0$")
            status(checks, guest, f"{STORAGE} create --mode raid1 --erase sdc sdc", 2)
            status(checks, guest, f"{STORAGE} create --mode raid1 --erase sdc", 2)
            status(checks, guest, f"{STORAGE} create --mode raid1 --erase sdc ../sdd", 2)
            status(checks, guest, f"{STORAGE} create --mode single --erase sda", 3)
            status(checks, guest, f"{STORAGE} create --mode single --erase sdb", 3)
            status(checks, guest, f"{STORAGE} create --mode raid1 --erase sdc sdd", 0)
            checks.expect(guest, "grep ' /data/vol1 ' /proc/mounts", r"^/dev/md1 ")
            checks.expect(guest, "grep -A1 '^md1' /proc/mdstat", r"raid1.*\n.*\[2/2\] \[UU\]")
            status(checks, guest, f"{STORAGE} create --mode single --erase sdc", 3)
            checks.expect(guest, "echo data > /data/vol1/probe && echo ok", r"^ok$")
            wait_clean(checks, guest, 1)
            # A reader that stops early must not make the command panic.
            code, output = guest.run(f"{STORAGE} list 2>&1 | head -n 0")
            checks.check("list into a closed pipe is quiet", "panic" not in output, output)
            guest.shutdown()
        with Guest(disks, snapshot=False) as guest:
            checks.expect(guest, "cat /data/vol1/probe", r"^data$")
            guest.shutdown()
        # One disk gone, a new empty one in its place.
        with Guest([ROOT, config, one, spare], snapshot=False) as guest:
            checks.expect(guest, f"{STORAGE} list", r"^vol1 raid1 degraded")
            checks.expect(guest, "cat /data/vol1/probe", r"^data$")
            status(checks, guest, f"{STORAGE} replace 1 sdd", 2)
            status(checks, guest, f"{STORAGE} replace --erase 1 sdd", 0)
            wait_clean(checks, guest, 1)
            checks.expect(guest, "cat /data/vol1/probe", r"^data$")

            status(checks, guest, f"{STORAGE} destroy 1", 2)
            status(checks, guest, f"{STORAGE} destroy --erase 1", 0)
            checks.expect(guest, f"{STORAGE} list", r"^sdc \d+ empty")
            status(checks, guest, f"{STORAGE} create --mode raid0 --erase sdc sdd", 0)
            checks.expect(guest, "df -m /data/vol1 | awk 'END {print ($2 > 3500)}'", r"^1$")
            status(checks, guest, f"{STORAGE} replace --erase 1 sdd", 3)
            status(checks, guest, f"{STORAGE} destroy --erase 1", 0)
            status(checks, guest, f"{STORAGE} create --mode single --erase sdc sdd", 0)
            checks.expect(guest, "df -m /data/vol1 /data/vol2 | awk 'NR>1 && $2 < 2100' | wc -l", r"^2$")
            status(checks, guest, f"{STORAGE} destroy --erase 2", 0)
            checks.expect(guest, f"{STORAGE} list", r"^sdd \d+ empty")
            guest.shutdown()

        foreign = ext4("/tmp/foreign.img", "DataVol1", 1100)
        before = subprocess.run(["sha256sum", foreign], check=True,
                                capture_output=True, text=True).stdout
        with Guest([ROOT, config, foreign], snapshot=False) as guest:
            checks.expect(guest, f"{STORAGE} list", r"^sdc \d+ foreign")
            checks.expect(guest, "grep -c /data/vol /proc/mounts", r"^0$")
            guest.shutdown()
        after = subprocess.run(["sha256sum", foreign], check=True,
                               capture_output=True, text=True).stdout
        checks.check("foreign disk is unchanged", before == after)
    except (pexpect.TIMEOUT, pexpect.EOF) as error:
        checks.check("guest answers", False, type(error).__name__)
    return checks.result()


if __name__ == "__main__":
    sys.exit(main())
