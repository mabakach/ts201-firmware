#!/usr/bin/env python3
"""Guest.run against a fake console whose output stalls until it gets input."""
import sys

import pexpect

import qemu

# Like the emulated serial port: the output stops in the middle and only goes on
# once a byte arrives. The next command line is echoed back to show what the
# shell would have received.
FAKE = r"""
import os, sys, tty
tty.setraw(0)
def line():
    data = b""
    while not data.endswith(b"\r") and not data.endswith(b"\n"):
        data += os.read(0, 1)
    return data[:-1].decode().split("\x15")[-1]
def send(text):
    os.write(1, text.encode())
line()
send("v")
os.read(0, 1)
send("ol1 clean\n__RC=0__\n" + qemu_prompt)
second = line()
send("[" + second + "]\n__RC=0__\n" + qemu_prompt)
# Stalls once more while it shuts down, then exits.
line()
send("Stopping network: O")
os.read(0, 1)
"""


# Stalls while booting. The shell starts only if the name arrives as typed.
BOOT = r"""
send("Sta")
os.read(0, 1)
send("rting\nts201 login: ")
if line() == "root":
    send("# ")
    line()
    send(qemu_prompt)
os.read(0, 1)
"""


def fake(script: str) -> qemu.Guest:
    """A Guest whose console is a script instead of QEMU."""
    common = FAKE.split("line()\nsend(\"v\")")[0]
    guest = qemu.Guest.__new__(qemu.Guest)
    guest.log = open("/tmp/console.log", "w+")
    guest.console = pexpect.spawn(
        sys.executable, ["-c", f"qemu_prompt = {qemu.PROMPT!r}\n{common}{script}"],
        encoding="utf-8", timeout=5)
    guest.console.logfile_read = guest.log
    return guest


def main() -> int:
    checks = qemu.Checks()
    qemu.STALL = 1
    guest = fake("line()\nsend(\"v\")" + FAKE.split("line()\nsend(\"v\")")[1])
    try:
        status, output = guest.run("list")
        checks.check("stalled output arrives", (status, output) == (0, "vol1 clean"),
                     output)
        status, output = guest.run("probe")
        checks.check("the next command is intact",
                     output == "[probe; echo __RC=$?__]", output)
        guest.shutdown()
        checks.check("a stall during the shutdown is overcome", True)
    except (pexpect.TIMEOUT, pexpect.EOF) as error:
        checks.check("stalled console recovers", False, type(error).__name__)
    guest.console.terminate(force=True)
    guest = fake(BOOT)
    try:
        with guest:
            checks.check("a stall while booting is overcome", True)
    except (pexpect.TIMEOUT, pexpect.EOF) as error:
        checks.check("a stall while booting is overcome", False, type(error).__name__)
    return checks.result()


if __name__ == "__main__":
    sys.exit(main())
