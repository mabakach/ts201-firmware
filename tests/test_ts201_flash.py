#!/usr/bin/env python3
"""Check the images that are written into the flash of the TS-201."""
import re
import struct
import subprocess
import sys
from pathlib import Path

from test_ts201_image import IMAGES, PARTITIONS, check, holds_xz_elf, node
import test_ts201_image as ram

CMDLINE = "console=ttyS0,115200 root=/dev/mtdblock1 rootfstype=squashfs ro"
# The update writes Kernel and System, the settings live in Config.
WRITABLE = {"Kernel", "System", "Config"}


def main() -> int:
    kernel = (IMAGES / "cuImage.ts201-nas").read_bytes()
    system = (IMAGES / "rootfs.squashfs").stat().st_size
    room = {name: size for name, _, size in PARTITIONS}
    magic, = struct.unpack_from(">I", kernel, 0)
    check("uImage magic", magic == 0x27051956, hex(magic))
    check("U-Boot only has to copy the image", kernel[31] == 0, kernel[31])
    check("kernel inside is xz compressed", holds_xz_elf(kernel))
    check("kernel fits its partition", len(kernel) <= room["Kernel"],
          f"{len(kernel)} of {room['Kernel']} bytes")
    check("system fits its partition", system <= room["System"],
          f"{system} of {room['System']} bytes")

    linux = next(Path("/output/build").glob("linux-[0-9]*"))
    config = (linux / ".config").read_text().splitlines()
    for line in ("CONFIG_CMDLINE_FORCE=y", f'CONFIG_CMDLINE="{CMDLINE}"',
                 "CONFIG_JFFS2_FS=y", "CONFIG_SQUASHFS=y",
                 "CONFIG_MTD_BLOCK=y"):
        check(f"kernel has {line}", line in config)

    tree = subprocess.run(
        [linux / "scripts/dtc/dtc", "-q", "-I", "dtb", "-O", "dts",
         linux / "arch/powerpc/boot/dts/ts201-nas.dtb"],
        check=True, capture_output=True, text=True).stdout
    check("board is qnap,ts201", 'compatible = "qnap,ts201";' in tree)
    found = []
    for body in re.findall(r"partition@[0-9a-f]+ \{(.*?)\};", tree, re.S):
        label = re.search(r'label = "([^"]*)"', body).group(1)
        offset, length = (int(x, 16) for x in re.search(
            r"reg = <(\S+) (\S+)>", body).groups())
        found.append((label, offset, length))
        expected = label not in WRITABLE
        check(f"partition {label} read-only: {expected}",
              ("read-only;" in body) == expected)
    check("partition layout", found == PARTITIONS, found)

    print(f"{ram.failed} check(s) failed")
    return 1 if ram.failed else 0


if __name__ == "__main__":
    sys.exit(main())
