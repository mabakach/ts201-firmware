#!/usr/bin/env python3
"""Turn the output of "make show-info" into the list the info page shows."""
import json
import sys


def release(info: dict, version: str, built: str, buildroot: str) -> str:
    packages = {
        package.get("name", key): package.get("version") or ""
        for key, package in info.items()
        if package.get("type") == "target" and not package.get("virtual")
    }
    # A commit after the release number says nothing to the reader.
    if "glibc" in packages:
        packages["glibc"] = packages["glibc"].split("-")[0]
    packages["buildroot"] = buildroot
    lines = [f"version\t{version}", f"built\t{built}"]
    lines += [f"package\t{name}\t{text}" for name, text in sorted(packages.items()) if text]
    return "\n".join(lines) + "\n"


if __name__ == "__main__":
    sys.stdout.write(release(json.load(sys.stdin), *sys.argv[1:4]))
