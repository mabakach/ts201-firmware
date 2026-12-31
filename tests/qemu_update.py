#!/usr/bin/env python3
"""`ts201-web flash` on a system that runs from a simulated flash.

The flash is memory the kernel does not use (phram), divided into System and
Kernel by mtdparts=. The memory of the guest is a file, so what was written is
there to check and to boot from again. (mtdblock on block2mtd hangs.)
"""
import subprocess
import sys
from pathlib import Path

import pexpect

from qemu import IMAGES, SSH_PORT, Checks, Guest, blank

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "board/ts201"))
from mkupdate import KERNEL_SIZE, SYSTEM_SIZE, package  # noqa: E402

FAKEROOT = "/output/host/bin/fakeroot"
TOOLS = "/output/host/bin"
MKFS = "/output/host/sbin/mkfs.ext4"
MIB = 1024 * 1024
# The guest has 128 MiB; the kernel gets the first 96, the flash sits above.
RAM = "/tmp/ram.img"
FLASH_AT = 96 * MIB
FLASH_SIZE = SYSTEM_SIZE + KERNEL_SIZE
# Where the partitions start in the flash.
SYSTEM_AT = 0
KERNEL_AT = SYSTEM_SIZE
OLD_KERNEL = b"\x27\x05\x19\x56" + b"old kernel " * 1000
NEW_KERNEL = b"\x27\x05\x19\x56" + bytes(range(256)) * 4096
APPEND = (f"mem={FLASH_AT // MIB}M rootfstype=squashfs "
          f"phram.phram=flash,{FLASH_AT:#x},{FLASH_SIZE:#x},0x20000 "
          f"mtdparts=flash:{SYSTEM_SIZE // 1024}k(System),{KERNEL_SIZE // 1024}k(Kernel)")


def flash_image(system: bytes, kernel: bytes) -> bytes:
    """The two partitions, erased bytes being 0xff."""
    return system.ljust(SYSTEM_SIZE, b"\xff") + kernel.ljust(KERNEL_SIZE, b"\xff")


def guest_with(flash: bytes, disks: list[str]) -> Guest:
    """Boot with this content of the flash; what the guest writes stays in RAM."""
    Path("/tmp/flash.img").write_bytes(flash)
    Path(RAM).unlink(missing_ok=True)
    return Guest(disks, root="/dev/mtdblock0", append=APPEND, snapshot=False, extra=(
        "-object", f"memory-backend-file,id=ram,size=128M,mem-path={RAM},share=on",
        "-machine", "memory-backend=ram",
        "-device", f"loader,file=/tmp/flash.img,addr={FLASH_AT:#x},force-raw=on"))


def flash_now() -> bytes:
    """The flash as the last guest left it."""
    with open(RAM, "rb") as ram:
        ram.seek(FLASH_AT)
        return ram.read(FLASH_SIZE)


def new_system() -> bytes:
    """The built system with another version number."""
    script = (f"{TOOLS}/unsquashfs -q -n -d /tmp/new {IMAGES}/rootfs.squashfs && "
              "sed -i 's/^version\\t.*/version\\t9.9.9/' /tmp/new/usr/share/ts201/release && "
              f"{TOOLS}/mksquashfs /tmp/new /tmp/new.squashfs -comp xz -noappend -quiet -no-progress")
    subprocess.run([FAKEROOT, "sh", "-c", script], check=True, stdout=subprocess.DEVNULL)
    return Path("/tmp/new.squashfs").read_bytes()


def host_key() -> str:
    scan = subprocess.run(["ssh-keyscan", "-p", str(SSH_PORT), "-t", "ed25519", "127.0.0.1"],
                          capture_output=True, text=True, timeout=120)
    return scan.stdout.strip()


def main() -> int:
    checks = Checks()
    old = Path(f"{IMAGES}/rootfs.squashfs").read_bytes()
    system = new_system()
    good = package(NEW_KERNEL, system, "9.9.9", "test")
    bad = good[:-1] + bytes([good[-1] ^ 1])
    flash = flash_image(old, OLD_KERNEL)
    config = blank("/tmp/config.img", 64)
    subprocess.run([MKFS, "-q", "-F", "-L", "ts201-config", config], check=True)
    # The packages come into the guest on a disk of their own.
    Path("/tmp/packages.img").write_bytes((good + bad).ljust((len(good + bad) // MIB + 1) * MIB, b"\0"))
    disks = [config, "/tmp/packages.img"]
    try:
        with guest_with(flash, disks) as guest:
            checks.expect(guest, "cat /proc/mtd", r'mtd0: 00c00000 00020000 "System"\n'
                                                  r'mtd1: 00200000 00020000 "Kernel"')
            checks.expect(guest, "echo kept > /config/probe && echo ok", r"^ok$")
            key = host_key()
            checks.expect(guest, f"head -c {len(good)} /dev/sdb > /tmp/good.update && echo ok", r"^ok$")
            checks.expect(guest, f"tail -c +{len(good) + 1} /dev/sdb | head -c {len(bad)}"
                                 " > /tmp/bad.update && echo ok", r"^ok$")
            checks.expect(guest, "ts201-web flash /tmp/bad.update 2>&1; echo $?",
                          r"beschädigt[\s\S]*^1$")
            checks.check("a damaged package changes nothing", flash_now() == flash)
            checks.expect(guest, "ls /run/ts201-flash.lock 2>&1", "No such file")
            guest.console.sendline("ts201-web flash /tmp/good.update")
            guest.expect(pexpect.EOF)  # it restarts, -no-reboot ends QEMU
            checks.check("restarted by itself", "update written, restarting" in guest.output(),
                         guest.output()[-600:])
        written = flash_now()
        checks.check("kernel partition holds the new kernel",
                     written[KERNEL_AT:] == NEW_KERNEL.ljust(KERNEL_SIZE, b"\xff"))
        checks.check("system partition holds the new system",
                     written[:SYSTEM_SIZE] == system.ljust(SYSTEM_SIZE, b"\xff"))
        with guest_with(written, disks) as guest:
            checks.expect(guest, "head -n 1 /usr/share/ts201/release", r"^version\t9\.9\.9$")
            checks.expect(guest, "cat /config/probe", r"^kept$")
            again = host_key()
            checks.check("SSH host key unchanged", bool(key) and again == key, again)
            guest.shutdown()
    except (pexpect.TIMEOUT, pexpect.EOF, subprocess.TimeoutExpired) as error:
        checks.check("guest answers", False, type(error).__name__)
    return checks.result()


if __name__ == "__main__":
    sys.exit(main())
