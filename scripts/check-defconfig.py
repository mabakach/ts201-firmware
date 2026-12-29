#!/usr/bin/env python3
"""Fail if a defconfig line is missing from the generated .config."""
import sys


def main(defconfig: str, config: str) -> int:
    with open(config) as f:
        present = set(f.read().splitlines())
    with open(defconfig) as f:
        wanted = [line for line in f.read().splitlines()
                  if line.startswith("BR2_") or line.endswith(" is not set")
                  or "=" in line and not line.startswith("#")]
    missing = [line for line in wanted if line not in present]
    for line in missing:
        print(f"missing from .config: {line}")
    return 1 if missing else 0


if __name__ == "__main__":
    sys.exit(main(*sys.argv[1:3]))
