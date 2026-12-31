#!/usr/bin/env python3
"""mkupdate.py: the header of the update package and what it refuses."""
import hashlib
import subprocess
import sys
import tempfile
from pathlib import Path

SCRIPT = Path(__file__).resolve().parent.parent / "board/ts201/mkupdate.py"
KERNEL = b"\x27\x05\x19\x56" + b"k" * 10
SYSTEM = b"hsqs" + b"s" * 10
RELEASE = "version\t0.2.0 (abc1234)\nbuilt\t2026-12-31 12:00 UTC\npackage\tbusybox\t1.0\n"

failed = 0


def check(name: str, ok: bool, detail: object = "") -> None:
    global failed
    failed += not ok
    print(f"{'PASS' if ok else 'FAIL'}: {name} {detail}".rstrip())


def run(directory: Path, kernel: bytes, system: bytes, release: str = RELEASE):
    for name, data in (("kernel", kernel), ("system", system),
                       ("release", release.encode())):
        (directory / name).write_bytes(data)
    output = directory / "out"
    output.unlink(missing_ok=True)
    result = subprocess.run(
        [sys.executable, str(SCRIPT), str(directory / "kernel"), str(directory / "system"),
         str(directory / "release"), str(output)],
        capture_output=True, text=True, timeout=60)
    return result, output


def main() -> int:
    with tempfile.TemporaryDirectory() as name:
        directory = Path(name)
        result, output = run(directory, KERNEL, SYSTEM)
        check("package is written", result.returncode == 0 and output.exists(), result.stderr)
        header = (
            "TS201-UPDATE 1\n"
            "board ts201\n"
            "version 0.2.0 (abc1234)\n"
            "built 2026-12-31 12:00 UTC\n"
            f"kernel {len(KERNEL)} {hashlib.sha256(KERNEL).hexdigest()}\n"
            f"system {len(SYSTEM)} {hashlib.sha256(SYSTEM).hexdigest()}\n"
            "\n"
        ).encode()
        data = output.read_bytes() if output.exists() else b""
        check("header, kernel, system and nothing else", data == header + KERNEL + SYSTEM,
              data[:len(header) + 4])

        for label, kernel, system, release in (
            ("kernel above 2 MiB", KERNEL + bytes(0x200000), SYSTEM, RELEASE),
            ("system above 12 MiB", KERNEL, SYSTEM + bytes(0xc00000), RELEASE),
            ("kernel without uImage magic", b"nope" + KERNEL, SYSTEM, RELEASE),
            ("system without SquashFS magic", KERNEL, b"nope" + SYSTEM, RELEASE),
            ("release without version", KERNEL, SYSTEM, "built\tnow\n"),
        ):
            result, output = run(directory, kernel, system, release)
            check(f"refuses {label}",
                  result.returncode != 0 and result.stderr.startswith("mkupdate: ")
                  and not output.exists(), result.stderr[:200])
    print(f"{failed} check(s) failed")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
