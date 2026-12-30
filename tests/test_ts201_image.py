#!/usr/bin/env python3
"""Check the image that is loaded into the RAM of the TS-201."""
import lzma
import re
import struct
import subprocess
import sys
from pathlib import Path

IMAGES = Path("/output/images")
# name, offset from the start of the flash, size
PARTITIONS = [
    ("Kernel", 0x000000, 0x200000),
    ("System", 0x200000, 0xc00000),
    ("Vendor", 0xe00000, 0x100000),
    ("U-Boot", 0xf00000, 0x040000),
    ("U-Boot Config", 0xf40000, 0x020000),
    ("Config", 0xf60000, 0x0a0000),
]
LOAD_ADDRESS = 0x02000000  # where "loadb" puts the file

failed = 0


def holds_xz_elf(data):
    for match in re.finditer(rb"\xfd7zXZ\x00", data):
        try:
            unpacker = lzma.LZMADecompressor()
            if unpacker.decompress(data[match.start():], 4) == b"\x7fELF":
                return True
        except lzma.LZMAError:
            pass
    return False


def check(name: str, ok: bool, detail: object = "") -> None:
    global failed
    failed += not ok
    print(f"{'PASS' if ok else 'FAIL'}: {name} {detail}".rstrip())


def node(tree: str, header: str) -> str:
    """Return the body of the first node whose line starts with header."""
    start = re.search(rf"^\s*{header}[^\n]*\{{$", tree, re.M)
    if not start:
        return ""
    depth, position = 1, start.end()
    while depth:
        brace = re.compile(r"[{}]").search(tree, position)
        depth += 1 if brace.group() == "{" else -1
        position = brace.end()
    return tree[start.end():position]


def main() -> int:
    image = (IMAGES / "cuImage.ts201").read_bytes()
    magic, = struct.unpack_from(">I", image, 0)
    size, load = struct.unpack_from(">II", image, 12)
    check("uImage magic", magic == 0x27051956, hex(magic))
    # QNAP's U-Boot 1.1.2 damaged the image while unpacking it on the device,
    # so it must only have to copy it.
    check("U-Boot only has to copy the image", image[31] == 0, image[31])
    data = image[64:64 + size]
    check("image ends below the download address",
          load + len(data) <= LOAD_ADDRESS, f"load {load:#x} + {len(data):#x}")
    check("kernel inside is xz compressed", holds_xz_elf(data))

    linux = next(Path("/output/build").glob("linux-[0-9]*"))
    board = (linux / "arch/powerpc/platforms/embedded6xx/ts201.c").read_text()
    check("board code creates a device for the flash", '"cfi-flash"' in board)
    check("board code enables the UART of the microcontroller",
          "out_8(uart + TS201_DCR, TS201_DCR_DUART)" in board)
    tree = subprocess.run(
        [linux / "scripts/dtc/dtc", "-q", "-I", "dtb", "-O", "dts",
         linux / "arch/powerpc/boot/dts/ts201.dtb"],
        check=True, capture_output=True, text=True).stdout
    check("board is qnap,ts201", 'compatible = "qnap,ts201";' in tree)
    check("128 MB RAM",
          "reg = <0x00 0x8000000>;" in node(tree, "memory"))

    found = []
    for body in re.findall(r"partition@[0-9a-f]+ \{(.*?)\};", tree, re.S):
        label = re.search(r'label = "([^"]*)"', body).group(1)
        offset, length = (int(x, 16) for x in re.search(
            r"reg = <(\S+) (\S+)>", body).groups())
        found.append((label, offset, length))
        check(f"partition {label} is read-only", "read-only;" in body)
    check("partition layout", found == PARTITIONS, found)

    print(f"image: {len(image)} bytes")
    print(f"{failed} check(s) failed")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
