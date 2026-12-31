#!/usr/bin/env python3
"""Put kernel and system into one update package for the web interface.

A text header of up to 4096 bytes, ending with an empty line, then the kernel,
then the system and nothing else. web/src/update/package.rs reads it.
"""
import hashlib
import sys
from pathlib import Path

KERNEL_SIZE = 0x200000
SYSTEM_SIZE = 0xc00000


def part(name: str, data: bytes, magic: bytes, room: int) -> str:
    if not data.startswith(magic):
        raise ValueError(f"the {name} does not start with {magic!r}")
    if len(data) > room:
        raise ValueError(f"the {name} has {len(data)} bytes, its partition {room}")
    return f"{name} {len(data)} {hashlib.sha256(data).hexdigest()}\n"


def package(kernel: bytes, system: bytes, version: str, built: str) -> bytes:
    if not version or not built:
        raise ValueError("version or build time is missing")
    header = ("TS201-UPDATE 1\nboard ts201\n"
              f"version {version}\nbuilt {built}\n"
              + part("kernel", kernel, b"\x27\x05\x19\x56", KERNEL_SIZE)
              + part("system", system, b"hsqs", SYSTEM_SIZE)
              + "\n")
    return header.encode() + kernel + system


def main(kernel: str, system: str, release: str, output: str) -> int:
    try:
        lines = dict(line.split("\t", 1) for line in Path(release).read_text().splitlines()
                     if line.startswith(("version\t", "built\t")))
        data = package(Path(kernel).read_bytes(), Path(system).read_bytes(),
                       lines.get("version", ""), lines.get("built", ""))
        Path(output).write_bytes(data)
    except (OSError, ValueError) as error:
        print(f"mkupdate: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main(*sys.argv[1:5]))
