#!/usr/bin/env python3
"""send-kernel.ksc must start a Kermit transfer on the given serial line."""
import os
import pty
import select
import shutil
import subprocess
import sys
import tempfile
import time
import tty
from pathlib import Path

SCRIPT = Path(__file__).parent.parent / "scripts" / "send-kernel.ksc"


def main() -> int:
    if not shutil.which("kermit"):
        print("SKIP: kermit is not installed (brew install c-kermit)")
        return 0
    master, slave = pty.openpty()
    tty.setraw(slave)  # a pty has a line discipline; a serial line has none
    with tempfile.NamedTemporaryFile(suffix=".bin") as image:
        image.write(b"x" * 100)
        image.flush()
        process = subprocess.Popen(
            ["kermit", "+", SCRIPT, os.ttyname(slave), image.name],
            stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT)
        sent, end = b"", time.monotonic() + 20
        # A Kermit transfer opens with SOH, length, sequence, type "S".
        while time.monotonic() < end and process.poll() is None:
            if select.select([master], [], [], 0.5)[0]:
                sent += os.read(master, 4096)
            start = sent.find(b"\x01")
            if start >= 0 and sent[start + 3:start + 4] == b"S":
                break
        else:
            process.kill()
            print("FAIL: no Kermit send packet:",
                  process.communicate()[0].decode(errors="replace")[-600:])
            return 1
        process.kill()
        process.communicate()
    print("PASS")
    return 0


if __name__ == "__main__":
    sys.exit(main())
