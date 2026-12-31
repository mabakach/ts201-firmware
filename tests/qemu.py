"""Boot the built system in QEMU and drive it over the serial console."""
import re
import shutil
import subprocess
import time

import pexpect

IMAGES = "/output/images"
PROMPT = "__TS201__# "
TIMEOUT = 300
STALL = 20  # seconds of silence before the console is nudged
SSH_PORT = 2222


class Guest:
    """A running guest. Use as a context manager.

    disks are attached as IDE disks in the given order (sda, sdb, ...); root is
    the kernel's root= argument. With snapshot=False writes stay in the files.
    network is QEMU's network backend: "user" has a DHCP server, "hubport,hubid=0"
    has nothing on the wire. capture names a pcap file of the traffic; extra
    are further arguments of QEMU.
    """

    def __init__(self, disks: list[str], root: str = "/dev/sda",
                 snapshot: bool = True, append: str = "",
                 forward: tuple[str, ...] = (), network: str = "user",
                 capture: str | None = None, extra: tuple[str, ...] = ()):
        # No QEMU machine boots this kernel on a 603e, so the system test uses
        # a 750. tests/cpu_603e.py checks the programs.
        nic = [network, "id=net0", "model=rtl8139"]
        if network == "user":
            nic += [f"hostfwd=tcp:127.0.0.1:{SSH_PORT}-:22", *forward]
        args = [
            "-M", "g3beige", "-cpu", "750", "-m", "128",
            "-nographic", "-vga", "none", "-no-reboot",
            "-kernel", f"{IMAGES}/vmlinux",
            "-append", f"console=ttyS0 rootwait root={root} {append}".strip(),
            "-nic", ",".join(nic),
        ]
        if capture:
            args += ["-object", f"filter-dump,id=dump,netdev=net0,file={capture}"]
        for index, disk in enumerate(disks):
            args += ["-drive",
                     f"file={disk},format=raw,if=ide,index={index}"]
        args += extra
        if snapshot:
            args.append("-snapshot")
        self.log = open("/tmp/console.log", "w+")
        self.console = pexpect.spawn("qemu-system-ppc", args, encoding="utf-8",
                                     codec_errors="replace", timeout=TIMEOUT)
        self.console.logfile_read = self.log

    def __enter__(self) -> "Guest":
        try:
            self.expect("login: ")
            self.boot_log = self.console.before
            self.console.sendline("root")
            self.expect("# ")
            # The quotes keep the echoed command from matching the new prompt.
            self.console.sendline("stty -echo; dmesg -n 1; PS1='__TS201''__# '")
            self.expect(re.escape(PROMPT))
        except (pexpect.TIMEOUT, pexpect.EOF):
            print(self.output())
            raise
        return self

    def __exit__(self, kind, value, traceback) -> None:
        if kind:
            print(self.output())
        self.console.terminate(force=True)

    def output(self) -> str:
        """The end of the console output, for failure messages."""
        self.log.seek(0)
        return "--- console ---\n" + self.log.read()[-4000:]

    def expect(self, pattern: str) -> None:
        """console.expect for output that may stall.

        The serial port of this QEMU machine sometimes stops sending until it
        receives a byte. Ctrl-U does that: it only empties the line being typed,
        in getty as in the shell.
        """
        deadline = time.monotonic() + TIMEOUT
        while True:
            try:
                self.console.expect(pattern, timeout=STALL)
                return
            except pexpect.TIMEOUT:
                if time.monotonic() >= deadline:
                    raise
                self.console.send("\x15")

    def run(self, cmd: str) -> tuple[int, str]:
        """Run cmd in the guest and return (exit status, output)."""
        self.console.sendline(f"{cmd}; echo __RC=$?__")
        self.expect(r"__RC=(\d+)__")
        status = int(self.console.match.group(1))
        output = self.console.before.replace("\r", "").strip()
        self.expect(re.escape(PROMPT))
        return status, output

    def ssh(self, *options: str, command: str) -> subprocess.CompletedProcess:
        return subprocess.run(
            ["ssh", "-p", str(SSH_PORT), "-o", "StrictHostKeyChecking=no",
             "-o", "UserKnownHostsFile=/dev/null", "-o", "LogLevel=ERROR",
             "-o", "BatchMode=yes", *options, "root@127.0.0.1", command],
            stdin=subprocess.DEVNULL, capture_output=True, text=True,
            timeout=120)

    def shutdown(self) -> None:
        """Flush the disks and end the guest (-no-reboot makes QEMU exit)."""
        self.console.sendline("reboot")
        self.expect(pexpect.EOF)


class Checks:
    """Count and print test results."""

    failed = 0

    def check(self, name: str, ok: bool, detail: object = "") -> None:
        self.failed += not ok
        print(f"{'PASS' if ok else 'FAIL'}: {name} {detail!r}")

    def expect(self, guest: Guest, cmd: str, pattern: str) -> None:
        status, output = guest.run(cmd)
        self.check(f"{cmd} (rc={status}) ->",
                   re.search(pattern, output, re.M) is not None, output)

    def result(self) -> int:
        print(f"{self.failed} check(s) failed")
        return 1 if self.failed else 0


def scratch(source: str, path: str) -> str:
    """A private copy of an image, for tests that keep their writes."""
    shutil.copyfile(source, path)
    return path


def blank(path: str, megabytes: int) -> str:
    with open(path, "wb") as disk:
        disk.truncate(megabytes * 1024 * 1024)
    return path
