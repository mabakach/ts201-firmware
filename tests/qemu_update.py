#!/usr/bin/env python3
"""An update on a system that runs from a simulated flash: first with
`ts201-web flash`, then from the web interface.

The flash is memory the kernel does not use (phram), divided into System and
Kernel by mtdparts=. The memory of the guest is a file, so what was written is
there to check and to boot from again. (mtdblock on block2mtd hangs.)
"""
import re
import subprocess
import sys
from pathlib import Path

import pexpect

from qemu import IMAGES, SSH_PORT, Checks, Guest, blank
from qemu_web import (FORWARD, HTTPS, PASSWORD, Browser, confirmed, fetch,
                      finished, login)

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


def guest_with(flash: bytes, disks: list[str], forward: tuple[str, ...] = ()) -> Guest:
    """Boot with this content of the flash; what the guest writes stays in RAM."""
    Path("/tmp/flash.img").write_bytes(flash)
    Path(RAM).unlink(missing_ok=True)
    return Guest(disks, root="/dev/mtdblock0", append=APPEND, snapshot=False, forward=forward, extra=(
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


def configuration() -> str:
    config = blank("/tmp/config.img", 64)
    subprocess.run([MKFS, "-q", "-F", "-L", "ts201-config", config], check=True)
    return config


def upload(browser: Browser, data: bytes) -> tuple[int, str]:
    """Send a package as the form of the system page does."""
    boundary = "----ts201test"
    body = (f"--{boundary}\r\nContent-Disposition: form-data; name=\"csrf\"\r\n\r\n"
            f"{browser.csrf}\r\n--{boundary}\r\nContent-Disposition: form-data; "
            "name=\"package\"; filename=\"ts201.update\"\r\n"
            "Content-Type: application/octet-stream\r\n\r\n").encode()
    body += data + f"\r\n--{boundary}--\r\n".encode()
    headers = {"Content-Type": f"multipart/form-data; boundary={boundary}"}
    if browser.cookie:
        headers["Cookie"] = browser.cookie
    status, _, page = fetch(f"https://127.0.0.1:{HTTPS}/update", body, headers)
    token = re.search(r'name="csrf" value="([^"]*)"', page)
    if token:
        browser.csrf = token.group(1)
    return status, page


def web_checks(checks: Checks, old: bytes, system: bytes, good: bytes, bad: bytes) -> None:
    """With a mirrored volume in use: what a person does in the browser."""
    disks = [configuration(), blank("/tmp/one.img", 2048), blank("/tmp/two.img", 2048)]
    with guest_with(flash_image(old, OLD_KERNEL), disks, FORWARD) as guest:
        browser = Browser()
        browser.open("/setup")
        status = browser.open("/setup", {"password": PASSWORD, "repeat": PASSWORD})[0]
        checks.check("password set", status == 303, status)
        browser.open("/")
        status = confirmed(browser, "/storage/create",
                           {"mode": "raid1", "disk_sdb": "on", "disk_sdc": "on"})
        checks.check("mirror created", status == 303, status)
        checks.check("mirror clean", *finished(browser, "raid1, in Ordnung", 900))
        checks.expect(guest, "echo data > /data/vol1/probe && echo ok", r"^ok$")

        status, page = upload(Browser(), good)
        checks.check("no upload without a login", status == 403, (status, page[-300:]))
        checks.expect(guest, "ls /tmp | grep -c ts201-update", r"^0$")

        browser.open("/system")
        status, page = upload(browser, bad)
        checks.check("a damaged package is reported",
                     status == 200 and "beschädigt" in page, (status, page[-600:]))
        checks.expect(guest, "ls /tmp | grep -c ts201-update", r"^0$")

        status, page = upload(browser, good)
        checks.check("the versions are shown",
                     status == 200 and "9.9.9 vom test" in page, (status, page[-900:]))
        status, _, page = browser.open("/update/install", {"version": "9.9.9", "built": "test"})
        checks.check("the update starts", status == 200 and "wird aktualisiert" in page,
                     (status, page[-600:]))
        guest.expect(pexpect.EOF)
    written = flash_now()
    checks.check("the flash holds the new system and kernel",
                 written == flash_image(system, NEW_KERNEL))
    with guest_with(written, disks, FORWARD) as guest:
        browser = Browser()
        login(checks, browser, PASSWORD, 303)
        status, _, page = browser.open("/info")
        checks.check("the info page shows the new version", "<dd>9.9.9</dd>" in page,
                     (status, page[-600:]))
        checks.expect(guest, "cat /data/vol1/probe", r"^data$")
        # Stopped cleanly: the mirror does not have to be compared again.
        checks.expect(guest, "ts201-web storage status", r"^vol1 clean$")
        guest.shutdown()


def main() -> int:
    checks = Checks()
    old = Path(f"{IMAGES}/rootfs.squashfs").read_bytes()
    system = new_system()
    good = package(NEW_KERNEL, system, "9.9.9", "test")
    bad = good[:-1] + bytes([good[-1] ^ 1])
    flash = flash_image(old, OLD_KERNEL)
    config = configuration()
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
        web_checks(checks, old, system, good, bad)
    except (pexpect.TIMEOUT, pexpect.EOF, subprocess.TimeoutExpired) as error:
        checks.check("guest answers", False, type(error).__name__)
    return checks.result()


if __name__ == "__main__":
    sys.exit(main())
