#!/usr/bin/env python3
"""check-defconfig.py must reject options that Kconfig silently dropped."""
import pathlib
import subprocess
import sys
import tempfile

script = pathlib.Path(__file__).parent.parent / "scripts" / "check-defconfig.py"


def check(defconfig: str, config: str) -> subprocess.CompletedProcess:
    with tempfile.TemporaryDirectory() as tmp:
        a, b = pathlib.Path(tmp, "defconfig"), pathlib.Path(tmp, "config")
        a.write_text(defconfig)
        b.write_text(config)
        return subprocess.run([sys.executable, script, a, b],
                              capture_output=True, text=True)


assert check("A=y\n# B is not set\n", "A=y\n# B is not set\nC=y\n").returncode == 0
dropped = check("A=y\nB=y\n", "A=y\n")
assert dropped.returncode == 1 and "B=y" in dropped.stdout, dropped
print("PASS")
