#!/usr/bin/env python3
"""ts201-pic and the RAID event handler, against a stub devmem."""
import os
import subprocess
import sys
import tempfile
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


# The second UART of the MPC8245. ts201-pic writes its registers itself:
# opening /dev/ttyS1 resets the TS-201.
UART = 0xfc004600
DEVMEM_STUB = """#!/bin/sh
if [ $# -ge 3 ]; then echo "$1 $3" >> {log}; else echo 0x60; fi
"""


def pic(directory: str, command: str):
    log = Path(directory) / "writes"
    stub = Path(directory) / "devmem"
    stub.write_text(DEVMEM_STUB.format(log=log))
    stub.chmod(0o755)
    log.write_text("")
    result = run(PIC, command, TS201_DEVMEM=str(stub))
    writes = [(int(a, 0) - UART, int(v, 0)) for a, v in
              (line.split() for line in log.read_text().splitlines())]
    return result, writes


def main() -> int:
    # 19200 8N1 from the 133 MHz bus clock: divisor 434.
    setup = [(3, 0x83), (0, 0xb2), (1, 0x01), (3, 0x03)]
    with tempfile.TemporaryDirectory() as directory:
        for command, byte in (("beep", "P"), ("led-green", "V"),
                              ("led-red", "W")):
            result, writes = pic(directory, command)
            check(f"ts201-pic {command} sets 19200 baud and sends {byte}",
                  result.returncode == 0 and writes == setup + [(0, ord(byte))],
                  (writes, result.stderr))
        result, writes = pic(directory, "off")
        check("an unknown command is refused and sends nothing",
              result.returncode == 2 and writes == [], result.stderr)
    result = run(PIC, "beep", TS201_DEVMEM="/nonexistent")
    check("without devmem it fails", result.returncode != 0, result.stderr)
    code = [line for line in PIC.read_text().splitlines()
            if not line.lstrip().startswith("#")]
    check("the serial port is never opened", "/dev/tty" not in "\n".join(code))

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
