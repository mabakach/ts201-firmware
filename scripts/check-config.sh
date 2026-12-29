#!/bin/sh
# Run inside the build container. Fail if an option of the defconfig, and with
# the argument "kernel" also of the kernel fragment, is missing from the result.
set -eu
src=$(cd "$(dirname "$0")/.." && pwd)
defconfig=$(sed -n 's/^BR2_DEFCONFIG="\(.*\)"$/\1/p' /output/.config)
python3 "$src/scripts/check-defconfig.py" "$defconfig" /output/.config
if [ "$1" = kernel ]; then
    python3 "$src/scripts/check-defconfig.py" "$src/board/ts201/linux.fragment" \
        /output/build/linux-[0-9]*/.config
fi
