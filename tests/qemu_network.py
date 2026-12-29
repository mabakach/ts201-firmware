#!/usr/bin/env python3
"""The network of the booted system: DHCP, and the fallback without a server."""
import os
import sys
import time

import pexpect

from qemu import IMAGES, Checks, Guest

ROOT = f"{IMAGES}/rootfs.squashfs"
ADDRESSES = "ip -4 addr show eth0"
SCRIPT = "/usr/share/udhcpc/default.script"
# The values the image was built with (local/network.conf).
FALLBACK = os.environ.get("TS201_FALLBACK_ADDRESS") or "192.168.1.50/24"
GATEWAY = os.environ.get("TS201_FALLBACK_GATEWAY") or "192.168.1.1"
DNS = (os.environ.get("TS201_FALLBACK_DNS") or "192.168.1.1 9.9.9.9").split()


def addresses(checks: Checks, guest: Guest, name: str, has: list, lacks: list) -> None:
    status, output = guest.run(ADDRESSES)
    checks.check(name, all(f"inet {a}" in output for a in has)
                 and not any(f"inet {a}" in output for a in lacks), output)


def bound(guest: Guest, address: str, router: str) -> None:
    """What udhcpc does on a lease."""
    guest.run(f"interface=eth0 ip={address} subnet=255.255.255.0 router={router} "
              f"{SCRIPT} bound")


def without_server(checks: Checks, guest: Guest) -> None:
    deadline = time.monotonic() + 60
    while FALLBACK not in guest.run(ADDRESSES)[1] and time.monotonic() < deadline:
        time.sleep(2)
    addresses(checks, guest, "without DHCP: fallback address", [FALLBACK], [])
    checks.expect(guest, "ip route", rf"^default via {GATEWAY} ")
    checks.expect(guest, "cat /etc/resolv.conf", rf"^nameserver {DNS[0]} ")
    guest.run("sleep 45")
    addresses(checks, guest, "still there after further rounds", [FALLBACK], [])

    bound(guest, "10.0.2.15", "10.0.2.2")
    addresses(checks, guest, "a later lease replaces it", ["10.0.2.15/24"], [FALLBACK])

    # From here on the test calls the script alone.
    guest.run("kill $(cat /run/udhcpc.eth0.pid); sleep 2; ip addr flush dev eth0")
    network, host = FALLBACK.split("/")[0].rsplit(".", 1)
    other = f"{network}.{77 if host != '77' else 78}"
    guest.run(f"interface=eth0 {SCRIPT} leasefail")
    bound(guest, other, GATEWAY)
    addresses(checks, guest, "a lease in the same subnet survives",
              [f"{other}/24"], [FALLBACK])
    checks.expect(guest, "ip route", rf"^default via {GATEWAY} ")

    guest.run("ip addr flush dev eth0")
    guest.run(f"interface=eth0 ARPING=false {SCRIPT} leasefail")
    addresses(checks, guest, "an address in use is not taken", [], [FALLBACK])
    checks.expect(guest, "grep -c 'fallback address in use' /var/log/messages", r"^[1-9]")


def announced(checks: Checks, capture: str, name: str, *labels: bytes) -> None:
    """The names in the multicast packets the guest sent."""
    with open(capture, "rb") as file:
        traffic = file.read()
    missing = [label for label in labels if label not in traffic]
    checks.check(name, not missing, missing)


def main() -> int:
    checks = Checks()
    try:
        with Guest([ROOT], network="hubport,hubid=0", capture="/tmp/alone.pcap") as guest:
            without_server(checks, guest)
        announced(checks, "/tmp/alone.pcap", "announced without DHCP",
                  b"\x05ts201\x05local", b"\x04_smb", b"\x06_https", b"\x04_ssh")
        with Guest([ROOT], capture="/tmp/mdns.pcap") as guest:
            addresses(checks, guest, "with DHCP: leased address", ["10.0.2.15/24"], [FALLBACK])
            guest.run("sleep 15")
            announced(checks, "/tmp/mdns.pcap", "announced with its services",
                      b"\x05ts201\x05local", b"\x04_smb", b"\x06_https", b"\x04_ssh")
            checks.expect(guest, "ps | grep -c '[a]vahi-daemon: running'", r"^[1-9]")
            guest.run("printf 'hostname = box\\n' > /config/ts201.conf && ts201-web apply && sleep 15")
            announced(checks, "/tmp/mdns.pcap", "a new name is announced", b"\x03box\x05local")
    except (pexpect.TIMEOUT, pexpect.EOF) as error:
        checks.check("guest answers", False, type(error).__name__)
    return checks.result()


if __name__ == "__main__":
    sys.exit(main())
