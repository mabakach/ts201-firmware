#!/usr/bin/env python3
"""Reports for .github/workflows/updates.yml. Prints nothing if there is nothing to report.

check_updates.py versions                      newer Buildroot or kernel releases
check_updates.py cves SBOM.json SHOW-INFO.json open CVEs of the packages on the device
"""
import json
import pathlib
import re
import subprocess
import sys
import urllib.request

ROOT = pathlib.Path(__file__).parent.parent
BUILDROOT_GIT = "https://gitlab.com/buildroot.org/buildroot.git"
KERNEL_RELEASES = "https://www.kernel.org/releases.json"
# GitHub refuses issue bodies over 65536 characters.
LIMIT = 60000


def current_versions(containerfile: str, defconfig: str) -> tuple:
    br = re.search(r"^ARG BUILDROOT_TAG=(\S+)$", containerfile, re.M)
    kernel = re.search(r'^BR2_LINUX_KERNEL_CUSTOM_VERSION_VALUE="([^"]+)"$', defconfig, re.M)
    if not br or not kernel:
        raise ValueError("pinned Buildroot or kernel version not found")
    return br[1], kernel[1]


def numbers(version: str) -> tuple:
    return tuple(int(part) for part in version.split("."))


def series(version: str) -> str:
    return ".".join(version.split(".")[:2])


def long_term(version: str) -> bool:
    """Buildroot supports the February release of every odd year for three years."""
    year, month = numbers(version)[:2]
    return month == 2 and year % 2 == 1


def version_report(br: str, kernel: str, br_tags: list, releases: dict) -> str:
    tags = [t for t in br_tags if re.fullmatch(r"\d{4}\.\d\d(\.\d+)?", t)]
    longterm = [r["version"] for r in releases["releases"] if r["moniker"] == "longterm"]
    if not tags or not longterm:
        raise ValueError("no Buildroot tags or no longterm kernels in the answer")

    lines = []
    if long_term(br):
        same = [t for t in tags if series(t) == series(br) and numbers(t) > numbers(br)]
        if same:
            lines.append(f"- Buildroot: {br} verwendet, {max(same, key=numbers)} verfügbar.")
        newer = [t for t in tags if long_term(t) and numbers(series(t)) > numbers(series(br))]
        if newer:
            lines.append(f"- Buildroot: neue Langzeitversion {max(newer, key=numbers)}.")
    else:
        # Cared for until the next release only.
        newer = [t for t in tags if numbers(t) > numbers(br)]
        if newer:
            lines.append(f"- Buildroot: {br} verwendet, {max(newer, key=numbers)} verfügbar. "
                         f"{series(br)} ist keine Langzeitversion.")

    same = [v for v in longterm if series(v) == series(kernel)]
    if not same:
        lines.append(f"- Linux: {series(kernel)} steht nicht mehr als Langzeitversion "
                     "auf kernel.org.")
    elif numbers(same[0]) > numbers(kernel):
        lines.append(f"- Linux: {kernel} verwendet, {same[0]} verfügbar.")
    return "".join(line + "\n" for line in lines)


def score(vulnerability: dict) -> float:
    return max((r.get("score", 0) for r in vulnerability.get("ratings", [])), default=0)


def cve_report(sbom: dict, show_info: dict) -> str:
    packages = {}
    for vulnerability in sbom.get("vulnerabilities", []):
        if vulnerability.get("analysis", {}).get("state") != "exploitable":
            continue
        for affected in vulnerability.get("affects", []):
            name = affected["ref"]
            # Host tools only run on the build machine.
            if show_info.get(name, {}).get("type") == "target":
                packages.setdefault(name, []).append(vulnerability)
    if not packages:
        return ""

    text = ("Laut NVD offene Schwachstellen der Pakete auf dem Gerät. Ob eine davon die "
            "TS-201 trifft, ist einzeln zu prüfen.\n")
    omitted = 0
    for name, found in sorted(packages.items()):
        found.sort(key=lambda v: (-score(v), v["id"]))
        text += f"\n## {name} {show_info[name].get('version', '')} ({len(found)})\n\n"
        # The kernel has too many to list them all.
        listed = [v for v in found if name != "linux" or score(v) >= 7]
        for vulnerability in listed:
            line = (f"- [{vulnerability['id']}](https://nvd.nist.gov/vuln/detail/"
                    f"{vulnerability['id']}) {score(vulnerability) or '?'}\n")
            if len(text) + len(line) > LIMIT:
                omitted += 1
            else:
                text += line
        if len(found) > len(listed):
            text += f"- {len(found) - len(listed)} weitere unter 7.0 oder ohne Bewertung\n"
    if omitted:
        text += f"\n{omitted} Einträge fehlen, das Issue ist sonst zu lang.\n"
    return text


def main(argv: list) -> None:
    if argv == ["versions"]:
        br, kernel = current_versions((ROOT / "build/Containerfile").read_text(),
                                      (ROOT / "configs/ts201_defconfig").read_text())
        refs = subprocess.run(["git", "ls-remote", "--tags", "--refs", BUILDROOT_GIT],
                              check=True, capture_output=True, text=True).stdout
        tags = [line.split("refs/tags/")[1] for line in refs.splitlines()]
        with urllib.request.urlopen(KERNEL_RELEASES, timeout=60) as answer:
            releases = json.load(answer)
        print(version_report(br, kernel, tags, releases), end="")
    elif len(argv) == 3 and argv[0] == "cves":
        sbom, show_info = (json.loads(pathlib.Path(p).read_text()) for p in argv[1:])
        print(cve_report(sbom, show_info), end="")
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    main(sys.argv[1:])
