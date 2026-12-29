#!/usr/bin/env python3
"""Run every program of the built image on an emulated 603e (user mode).

The system test boots on a PowerPC 750 and starts only some programs. This runs
all of them with --version under qemu-ppc -cpu 603e, which kills a program that
executes an instruction outside that model with SIGILL. QEMU gives the 603e and
the 750 the same user-level instructions, so the gain is breadth. Neither kernel
code nor paths that --version does not reach are covered.
"""
import os
import signal
import subprocess
import sys
import tempfile
from pathlib import Path

TARGET = Path("/output/target")
CC = "/output/host/bin/powerpc-buildroot-linux-gnu-gcc"
BIN_DIRS = ("bin", "sbin", "usr/bin", "usr/sbin")

# fsqrt is optional in the PowerPC architecture and missing on the 603e.
CANARY = """
int main(void) {
    double x = 2.0;
    __asm__ volatile("fsqrt %0,%0" : "+d"(x));
    return 0;
}
"""


def illegal_instruction(program: Path) -> bool:
    command = ["qemu-ppc", "-cpu", "603e", "-L", str(TARGET), str(program),
               "--version"]
    process = subprocess.Popen(command, stdin=subprocess.DEVNULL,
                               stdout=subprocess.DEVNULL,
                               stderr=subprocess.DEVNULL, cwd="/tmp",
                               start_new_session=True)
    try:
        return process.wait(timeout=10) == -signal.SIGILL
    except subprocess.TimeoutExpired:
        os.killpg(process.pid, signal.SIGKILL)
        process.wait()
        return False


def programs() -> list[Path]:
    found = []
    for directory in BIN_DIRS:
        for path in sorted((TARGET / directory).iterdir()):
            # Symlinks are busybox applets or aliases of a file listed anyway.
            if path.is_symlink() or not path.is_file():
                continue
            with path.open("rb") as file:
                if file.read(4) == b"\x7fELF":
                    found.append(path)
    return found


def main() -> int:
    with tempfile.TemporaryDirectory() as directory:
        source = Path(directory, "canary.c")
        source.write_text(CANARY)
        canary = Path(directory, "canary")
        subprocess.run([CC, "-o", str(canary), str(source)], check=True)
        if not illegal_instruction(canary):
            print("FAIL: canary with a non-603e instruction was not caught")
            return 1

    found = programs()
    if not found:
        print(f"FAIL: no programs found in {TARGET}")
        return 1
    bad = [path for path in found if illegal_instruction(path)]
    for path in bad:
        print(f"FAIL: illegal instruction on 603e: {path.relative_to(TARGET)}")
    print(f"{len(found)} program(s) run on 603e, {len(bad)} failed")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
