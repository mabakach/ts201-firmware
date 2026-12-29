#!/usr/bin/env python3
"""ts201-web storage on two empty disks, and one with foreign data."""
import re
import subprocess
import sys
import time

import pexpect

from qemu import IMAGES, Checks, Guest, blank

ROOT = f"{IMAGES}/rootfs.squashfs"
MKFS = "/output/host/sbin/mkfs.ext4"
STORAGE = "ts201-web storage"
GROW = 2048  # MiB
RESYNC_PATIENCE = 900  # seconds


def ext4(path: str, label: str, megabytes: int) -> str:
    blank(path, megabytes)
    subprocess.run([MKFS, "-q", "-F", "-L", label, path], check=True)
    return path


def digest(path: str) -> str:
    return subprocess.run(["sha256sum", path], check=True,
                          capture_output=True, text=True).stdout


def status(checks: Checks, guest: Guest, cmd: str, expected: int) -> None:
    code, output = guest.run(f"{cmd} 2>&1")
    checks.check(f"{cmd} -> exit {expected}", code == expected, output)


def wait_clean(checks: Checks, guest: Guest, volume: int) -> None:
    # A resync takes minutes on a loaded host: poll in short commands, so that
    # no single one runs into the console timeout.
    deadline = time.monotonic() + RESYNC_PATIENCE
    while True:
        code, output = guest.run(f"sleep 5; {STORAGE} list")
        clean = re.search(rf"^vol{volume} raid1 clean", output, re.M) is not None
        if clean or time.monotonic() > deadline:
            break
    checks.check(f"vol{volume} becomes clean", clean, output)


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

        # The disk that was pulled comes back and also calls itself vol1: which
        # one is meant cannot be told, so nothing is destroyed.
        with Guest(disks, snapshot=False) as guest:
            status(checks, guest, f"{STORAGE} destroy --erase 1", 3)
            checks.expect(guest, f"{STORAGE} list | grep -c '^vol1 '", r"^2$")
            guest.shutdown()

        # Destroying leaves nothing behind that a new array would show again.
        fresh = [ROOT, config, blank("/tmp/three.img", GROW), blank("/tmp/four.img", GROW)]
        with Guest(fresh, snapshot=False) as guest:
            status(checks, guest, f"{STORAGE} create --mode raid1 --erase sdc sdd", 0)
            wait_clean(checks, guest, 1)
            status(checks, guest, f"{STORAGE} destroy --erase 1", 0)
            checks.expect(
                guest,
                "sgdisk -n 1:0:0 /dev/sdc >/dev/null && sgdisk -n 1:0:0 /dev/sdd >/dev/null "
                "&& sleep 1 && mdadm --create /dev/md1 --run --level=1 --raid-devices=2 "
                "--metadata=1.2 --assume-clean /dev/sdc1 /dev/sdd1 >/dev/null 2>&1; "
                "blkid /dev/md1 | grep -c ts201-vol", r"^0$")
            # An array without a file system, as after a power cut in create.
            guest.shutdown()

        with Guest(fresh, snapshot=False) as guest:
            checks.expect(guest, "mdadm --stop /dev/md1 >/dev/null 2>&1; echo ok", r"^ok$")
            status(checks, guest, f"{STORAGE} create --mode raid1 --erase sdc sdd", 0)
            wait_clean(checks, guest, 1)
            checks.expect(guest, "umount /data/vol1 && dd if=/dev/zero of=/dev/md1 bs=1M "
                          "count=1 2>/dev/null && sync && echo ok", r"^ok$")
            guest.shutdown()
        with Guest(fresh, snapshot=False) as guest:
            checks.expect(guest, f"{STORAGE} list", r"^vol1 incomplete sdc sdd")
            status(checks, guest, f"{STORAGE} status", 1)
            status(checks, guest, f"{STORAGE} destroy --erase 1", 0)
            checks.expect(guest, f"{STORAGE} list", r"^sdc \d+ empty")
            # A failed disk is erased with its volume.
            status(checks, guest, f"{STORAGE} create --mode raid1 --erase sdc sdd", 0)
            wait_clean(checks, guest, 1)
            checks.expect(guest, "mdadm /dev/md1 --fail /dev/sdd1 >/dev/null 2>&1; echo ok", r"^ok$")
            status(checks, guest, f"{STORAGE} destroy --erase 1", 0)
            checks.expect(guest, "mdadm --examine --scan | grep -c ARRAY", r"^0$")
            # So is a disk that dropped out before the last boot.
            status(checks, guest, f"{STORAGE} create --mode raid1 --erase sdc sdd", 0)
            wait_clean(checks, guest, 1)
            checks.expect(guest, "mdadm /dev/md1 --fail /dev/sdd1 >/dev/null 2>&1; sync; echo ok", r"^ok$")
            guest.shutdown()
        with Guest(fresh, snapshot=False) as guest:
            checks.expect(guest, f"{STORAGE} list", r"^vol1 raid1 degraded sdc$")
            status(checks, guest, f"{STORAGE} destroy --erase 1", 0)
            checks.expect(guest, "mdadm --examine --scan | grep -c ARRAY", r"^0$")
            status(checks, guest, f"{STORAGE} create --mode raid0 --erase sdc sdd", 0)
            guest.shutdown()
        # Half of a stripe: it cannot run, but it can be seen and destroyed.
        with Guest(fresh[:3], snapshot=False) as guest:
            checks.expect(guest, f"{STORAGE} list", r"^vol1 incomplete sdc")
            status(checks, guest, f"{STORAGE} destroy --erase 1", 0)
            checks.expect(guest, f"{STORAGE} list", r"^sdc \d+ empty")
            guest.shutdown()

        # A disk as the QNAP system leaves it: partitioned, RAID 0.90, own names.
        qnap = blank("/tmp/qnap.img", 1100)
        with Guest([ROOT, config, qnap], snapshot=False) as guest:
            checks.expect(
                guest,
                "sgdisk -n 1:0:0 -t 1:FD00 /dev/sdc >/dev/null && sleep 1 && "
                "mdadm --create /dev/md0 --run --force --level=1 --raid-devices=1 "
                "--metadata=0.90 /dev/sdc1 >/dev/null 2>&1 && "
                "mkfs.ext4 -q -F -L DataVol1 /dev/md0 && mdadm --stop /dev/md0 >/dev/null 2>&1 "
                "&& sync && echo made", r"^made$")
            guest.shutdown()
        before = digest(qnap)
        with Guest([ROOT, config, qnap], snapshot=False) as guest:
            checks.expect(guest, f"{STORAGE} list", r"^sdc \d+ foreign")
            checks.expect(guest, "grep -c '^md' /proc/mdstat", r"^0$")
            guest.shutdown()
        checks.check("QNAP-like disk is unchanged", before == digest(qnap))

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
