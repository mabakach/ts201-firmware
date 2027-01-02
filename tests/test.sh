#!/bin/sh
# Verify the QEMU build: configuration first, then boot it.
set -eu
cd "$(dirname "$0")/.."
python3 tests/test_check_defconfig.py
python3 tests/test_check_updates.py
sh tests/test_backup_flash.sh
python3 tests/test_ts201_pic.py
python3 tests/test_mkupdate.py
./build.sh run sh /src/scripts/check-config.sh kernel
./build.sh run python3 /src/tests/cpu_603e.py
./build.sh run python3 /src/tests/test_image_size.py
./build.sh run python3 /src/tests/test_qemu_console.py
./build.sh run python3 /src/tests/qemu_smoke.py
./build.sh run sh -c 'PATH=/output/host/bin:$PATH CARGO_HOME=/tmp/cargo cargo test --quiet --offline --locked --manifest-path /src/web/Cargo.toml --target-dir /tmp/target'
./build.sh run sh /src/tests/test_fallback_check.sh
./build.sh run python3 /src/tests/qemu_boot.py
./build.sh run python3 /src/tests/qemu_network.py
./build.sh run python3 /src/tests/qemu_persist.py
./build.sh run python3 /src/tests/qemu_update.py
./build.sh run python3 /src/tests/qemu_disks.py
./build.sh run python3 /src/tests/qemu_services.py
./build.sh run python3 /src/tests/qemu_web.py
./build.sh run python3 /src/tests/qemu_health.py
