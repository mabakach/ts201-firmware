#!/bin/sh
# Run inside the build container. Fail if an option of the defconfig, and with
# the argument "kernel" also of a kernel fragment, is missing from the result.
set -eu
src=$(cd "$(dirname "$0")/.." && pwd)
value() { sed -n "s/^$1=\"\(.*\)\"\$/\1/p" /output/.config; }

defconfig=$(value BR2_DEFCONFIG)
python3 "$src/scripts/check-defconfig.py" "$defconfig" /output/.config
if [ "$1" = kernel ]; then
    for fragment in $(value BR2_LINUX_KERNEL_CONFIG_FRAGMENT_FILES |
                      sed "s|\$(BR2_EXTERNAL_TS201_PATH)|$src|g"); do
        python3 "$src/scripts/check-defconfig.py" "$fragment" \
            /output/build/linux-[0-9]*/.config
    done
fi
