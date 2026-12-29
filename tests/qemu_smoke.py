#!/usr/bin/env python3
"""Boot the built image in QEMU and check it from the serial console."""
import re
import subprocess
import sys
import tempfile
from pathlib import Path

import pexpect

# No QEMU machine boots this kernel on a 603e, so the system test uses a 750.
# tests/cpu_603e.py checks the instruction set of the programs.
QEMU = [
    "qemu-system-ppc", "-M", "g3beige", "-cpu", "750", "-m", "128",
    "-nographic", "-vga", "none", "-snapshot",
    "-kernel", "/output/images/vmlinux",
    "-drive", "file=/output/images/rootfs.ext2,format=raw",
    "-append", "console=ttyS0 rootwait root=/dev/sda",
    "-nic", "user,model=rtl8139,hostfwd=tcp:127.0.0.1:2222-:22",
]
PROMPT = "__TS201__# "
TIMEOUT = 300

# (command, regex the output must match). Later tasks only append here.
CHECKS: list[tuple[str, str]] = [
    ("uname -r", r"^6\.18\.71"),
    ("uname -m", r"^ppc$"),
    ("grep -m1 '^cpu' /proc/cpuinfo", r"750"),
    ("awk '/MemTotal/ {print ($2 < 131072)}' /proc/meminfo", r"^1$"),
    ("mdadm --version 2>&1", r"mdadm - v"),
    ("ksmbd.mountd --version 2>&1", r"ksmbd-tools version"),
    ("command -v exportfs || echo none", r"^none$"),
    ("lighttpd -v", r"lighttpd/1\.4.*ssl"),
    ("command -v dropbear", r"dropbear$"),
    ("smartctl --version", r"smartctl \d"),
    ("grep -cw nfsd /proc/filesystems", r"^0$"),
    ("cat /proc/mdstat", r"Personalities :.*\[raid1\]"),
    ("test -d /sys/class/ksmbd-control && echo present", r"^present$"),
    ("ts201-web --version", r"^ts201-web 0\.1\.0$"),
]

console: pexpect.spawn


def boot() -> None:
    global console
    console = pexpect.spawn(QEMU[0], QEMU[1:], encoding="utf-8",
                            codec_errors="replace", timeout=TIMEOUT)
    console.logfile_read = open("/tmp/console.log", "w+")
    console.expect("login: ")
    console.sendline("root")
    console.expect("# ")
    # The quotes keep the echoed command from matching the new prompt.
    console.sendline("stty -echo; dmesg -n 1; PS1='__TS201''__# '")
    console.expect_exact(PROMPT)


def run(cmd: str) -> tuple[int, str]:
    """Run cmd in the guest and return (exit status, output)."""
    console.sendline(f"{cmd}; echo __RC=$?__")
    console.expect(r"__RC=(\d+)__")
    status = int(console.match.group(1))
    output = console.before.replace("\r", "").strip()
    console.expect_exact(PROMPT)
    return status, output


def ssh(*options: str, command: str) -> subprocess.CompletedProcess:
    return subprocess.run(
        ["ssh", "-p", "2222", "-o", "StrictHostKeyChecking=no",
         "-o", "UserKnownHostsFile=/dev/null", "-o", "LogLevel=ERROR",
         "-o", "BatchMode=yes", *options, "root@127.0.0.1", command],
        stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=120)


def check_ssh() -> int:
    """Check key-only SSH login and return the number of failed checks."""
    failed = 0
    with tempfile.TemporaryDirectory() as directory:
        key = Path(directory, "key")
        subprocess.run(["ssh-keygen", "-q", "-t", "ed25519", "-N", "",
                        "-f", str(key)], check=True)
        public = key.with_suffix(".pub").read_text().strip()
        # A throwaway key, placed at run time: the image holds none.
        run("mkdir -p /root/.ssh && chmod 700 /root/.ssh && "
            f"echo '{public}' > /root/.ssh/authorized_keys")

        login = ssh("-i", str(key), command="uname -m")
        ok = login.stdout.strip() == "ppc"
        failed += not ok
        print(f"{'PASS' if ok else 'FAIL'}: ssh with key -> "
              f"{login.stdout.strip() or login.stderr.strip()!r}")

        denied = ssh("-o", "PubkeyAuthentication=no", command="true")
        ok = (denied.returncode != 0
              and "Permission denied (publickey)." in denied.stderr)
        failed += not ok
        print(f"{'PASS' if ok else 'FAIL'}: ssh without key -> "
              f"{denied.stderr.strip()!r} (rc={denied.returncode})")
    return failed


def main() -> int:
    failed = 0
    try:
        boot()
        for cmd, pattern in CHECKS:
            status, output = run(cmd)
            ok = re.search(pattern, output, re.M) is not None
            failed += not ok
            print(f"{'PASS' if ok else 'FAIL'}: {cmd} -> {output!r} (rc={status})")
        failed += check_ssh()
    except (pexpect.TIMEOUT, pexpect.EOF, subprocess.TimeoutExpired) as error:
        print(f"FAIL: guest did not answer ({type(error).__name__})")
        failed += 1
    if failed:
        console.logfile_read.seek(0)
        print("--- console ---", console.logfile_read.read()[-4000:], sep="\n")
    print(f"{failed} check(s) failed")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
