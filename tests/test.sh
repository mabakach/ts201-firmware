#!/bin/sh
# Verify the QEMU build: configuration first, then boot it.
set -eu
cd "$(dirname "$0")/.."
python3 tests/test_check_defconfig.py
./build.sh run python3 /src/scripts/check-defconfig.py \
    /src/configs/ts201_qemu_defconfig /output/.config
./build.sh run python3 /src/tests/cpu_603e.py
./build.sh run python3 /src/tests/qemu_smoke.py
