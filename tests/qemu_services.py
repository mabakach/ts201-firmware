#!/usr/bin/env python3
"""SMB and SSH are served as /config/ts201.conf says."""
import subprocess
import sys
import tempfile
from pathlib import Path

import pexpect

from qemu import IMAGES, Checks, Guest, blank

ROOT = f"{IMAGES}/rootfs.squashfs"
SMB_PORT = 4450
FORWARD = (f"hostfwd=tcp:127.0.0.1:{SMB_PORT}-:445",)

CONFIG = """hostname = box
[user anna]
uid = 1000
[user bert]
uid = 1001
[share photos]
rw = anna
ro = bert
[share later]
volume = 2
rw = anna
"""


def smb(share: str, user: str, password: str, command: str,
        patience: int = 20) -> str:
    """patience: seconds the client waits for one answer."""
    done = subprocess.run(
        ["smbclient", f"//127.0.0.1/{share}", "-p", str(SMB_PORT), "-t", str(patience),
         "-U", f"{user}%{password}", "-c", command],
        cwd="/tmp", capture_output=True, text=True,
        timeout=120 + patience)
    return f"rc={done.returncode} {done.stdout}{done.stderr}".strip()


def write_config(checks: Checks, guest: Guest, text: str) -> None:
    lines = " ".join(f"'{line}'" for line in text.splitlines())
    checks.expect(guest, f"printf '%s\\n' {lines} > /config/ts201.conf && echo ok",
                  r"^ok$")


def apply(checks: Checks, guest: Guest) -> str:
    status, output = guest.run("ts201-web apply 2>&1")
    checks.check("ts201-web apply -> exit 0", status == 0, output)
    return output


def check_smb(checks: Checks, when: str) -> None:
    done = smb("photos", "anna", "geheim", "put f; ls")
    checks.check(f"{when}: anna writes", done.startswith("rc=0") and " f " in done, done)
    done = smb("photos", "anna", "falsch", "ls")
    checks.check(f"{when}: wrong password", "NT_STATUS_LOGON_FAILURE" in done, done)
    done = smb("photos", "bert", "bertpw", "get f got")
    checks.check(f"{when}: bert reads", done.startswith("rc=0"), done)
    done = smb("photos", "bert", "bertpw", "put f g")
    checks.check(f"{when}: bert may not write", "NT_STATUS_ACCESS_DENIED" in done, done)


def main() -> int:
    checks = Checks()
    config = blank("/tmp/config.img", 64)
    subprocess.run(["/output/host/sbin/mkfs.ext4", "-q", "-F", "-L",
                    "ts201-config", config], check=True)
    disks = [ROOT, config, blank("/tmp/data.img", 2048)]
    Path("/tmp/f").write_text("from the test\n")
    with tempfile.TemporaryDirectory() as directory:
        key = Path(directory, "key")
        subprocess.run(["ssh-keygen", "-q", "-t", "ed25519", "-N", "",
                        "-f", str(key)], check=True)
        public = key.with_suffix(".pub").read_text().strip()
        with_key = CONFIG.replace("[user anna]", f"[ssh]\nkey = {public}\n[user anna]")
        try:
            with Guest(disks, snapshot=False, forward=FORWARD) as guest:
                status, output = guest.run(
                    "ts201-web storage create --mode single --erase sdc 2>&1")
                checks.check("volume created", status == 0, output)
                write_config(checks, guest, with_key)
                output = apply(checks, guest)
                checks.check("missing volume is reported", "later" in output, output)
                for user, password in (("anna", "geheim"), ("bert", "bertpw")):
                    status, output = guest.run(
                        f"echo {password} | ts201-web passwd {user} 2>&1")
                    checks.check(f"password of {user} set", status == 0, output)
                checks.expect(guest, "hostname", r"^box$")
                check_smb(checks, "after apply")
                # ksmbd answers like for any unknown share (access denied).
                done = smb("later", "anna", "geheim", "ls")
                checks.check("share on a missing volume is not offered",
                             "tree connect failed" in done, done)
                login = guest.ssh("-i", str(key), command="echo in")
                checks.check("key from the file may log in",
                             login.stdout.strip() == "in", login.stderr.strip())
                guest.shutdown()
            with Guest(disks, snapshot=False, forward=FORWARD) as guest:
                check_smb(checks, "after reboot")
                write_config(checks, guest, with_key.replace(
                    "[ssh]", "[ssh]\nenabled = no"))
                apply(checks, guest)
                checks.expect(guest, "pidof dropbear || echo none", r"^none$")
                write_config(checks, guest, "[user root]\n")
                status, output = guest.run("ts201-web apply 2>&1")
                checks.check("faulty file -> exit 1", status == 1, output)
                guest.shutdown()
            with Guest(disks, snapshot=False, forward=FORWARD) as guest:
                checks.check("faulty file is reported on the console",
                             "line 1:" in guest.boot_log)
                checks.expect(guest, "pidof dropbear || echo none", r"^none$")
                check_smb(checks, "with the last good file")
                # Without a good file the device still gets DHCP and SSH.
                checks.expect(guest, "rm /config/ts201.conf.good && sync && echo ok",
                              r"^ok$")
                guest.shutdown()
            with Guest(disks, snapshot=False, forward=FORWARD) as guest:
                checks.expect(guest, "ip -4 addr show eth0", r"inet 10\.0\.2\.15/")
                checks.expect(guest, "pidof dropbear > /dev/null && echo running",
                              r"^running$")
                guest.shutdown()
        except (pexpect.TIMEOUT, pexpect.EOF, subprocess.TimeoutExpired) as error:
            checks.check("guest answers", False, type(error).__name__)
    return checks.result()


if __name__ == "__main__":
    sys.exit(main())
