#!/usr/bin/env python3
"""ts201-pic and the RAID event handler, against a pseudo terminal."""
import os
import subprocess
import sys
import tempfile
import termios
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent / "board/ts201/system-overlay"
PIC = ROOT / "usr/sbin/ts201-pic"
EVENT = ROOT / "usr/libexec/ts201/raid-event"

failed = 0


def check(name: str, ok: bool, detail: object = "") -> None:
    global failed
    failed += not ok
    print(f"{'PASS' if ok else 'FAIL'}: {name} {detail}".rstrip())


def run(script: Path, *arguments: str, **environment: str):
    return subprocess.run(["sh", str(script), *arguments], capture_output=True,
                          text=True, env=os.environ | environment, timeout=20)


def sent(master: int) -> bytes:
    try:
        return os.read(master, 100)
    except BlockingIOError:
        return b""


def main() -> int:
    master, slave = os.openpty()
    os.set_blocking(master, False)
    device = os.ttyname(slave)
    for command, byte in (("beep", b"P"), ("led-green", b"V"),
                          ("led-red", b"W")):
        result = run(PIC, command, TS201_PIC_DEVICE=device)
        got = sent(master)
        check(f"ts201-pic {command} sends {byte!r}",
              result.returncode == 0 and got == byte, (got, result.stderr))
    speed = termios.tcgetattr(slave)[4]
    check("the port runs at 19200 baud", speed == termios.B19200, speed)

    result = run(PIC, "off", TS201_PIC_DEVICE=device)
    check("an unknown command is refused and sends nothing",
          result.returncode == 2 and sent(master) == b"", result.stderr)
    result = run(PIC, "beep", TS201_PIC_DEVICE="/nonexistent")
    check("without the port it fails", result.returncode == 1, result.stderr)

    with tempfile.TemporaryDirectory() as directory:
        log = Path(directory) / "calls"
        stub = Path(directory) / "ts201-pic"
        stub.write_text(f'#!/bin/sh\necho "$1" >> {log}\n')
        stub.chmod(0o755)
        for event, expected in (("Fail", "led-red"),
                                ("DegradedArray", "led-red"),
                                ("RebuildFinished", "led-green"),
                                ("NewArray", "")):
            log.write_text("")
            result = run(EVENT, event, "/dev/md0", TS201_PIC=str(stub))
            calls = log.read_text().split()
            check(f"RAID event {event} -> {expected or 'nothing'}",
                  result.returncode == 0 and calls == expected.split(),
                  (calls, result.stderr))
    print(f"{failed} check(s) failed")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
