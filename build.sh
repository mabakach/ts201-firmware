#!/bin/sh
# Run Buildroot inside a container.
#   ./build.sh <make target...>   run make with this repo as BR2_EXTERNAL
#   ./build.sh shell              open a shell in the build container
#   ./build.sh run <command...>   run a command in the build container
# TS201_OUTPUT names the output volume (default ts201-output).
set -eu

repo=$(cd "$(dirname "$0")" && pwd)
min_mem=${TS201_MIN_MEM_BYTES:-7500000000}

mem=$(podman info --format '{{.Host.MemTotal}}')
if [ "$mem" -lt "$min_mem" ]; then
    echo "error: not enough memory in podman VM ($mem bytes, need $min_mem)" >&2
    exit 1
fi

podman build --quiet -t ts201-build -f "$repo/build/Containerfile" "$repo/build" >/dev/null

# Fallback address of the image, see docs/handbuch/Image-bauen.md.
[ -f "$repo/local/network.conf" ] && . "$repo/local/network.conf"

# The commit the image is built from, for its info page.
revision=$(git -C "$repo" rev-parse --short HEAD 2>/dev/null || true)
[ -z "$revision" ] || [ -z "$(git -C "$repo" status --porcelain)" ] || revision="$revision-geändert"

tty=
[ -t 0 ] && [ -t 1 ] && tty=-t

run() {
    podman run --rm -i $tty \
        -e TS201_FALLBACK_ADDRESS="${TS201_FALLBACK_ADDRESS-}" \
        -e TS201_FALLBACK_GATEWAY="${TS201_FALLBACK_GATEWAY-}" \
        -e TS201_FALLBACK_DNS="${TS201_FALLBACK_DNS-}" \
        -e TS201_REVISION="$revision" \
        -v "$repo":/src:ro \
        -v "${TS201_OUTPUT:-ts201-output}":/output \
        -v ts201-dl:/dl \
        ts201-build "$@"
}

case "${1:-}" in
    shell) run bash; exit ;;
    run) shift; run "$@"; exit ;;
esac

external=
[ -f "$repo/external.desc" ] && external=BR2_EXTERNAL=/src

# What to verify afterwards. The kernel .config is only current after a full build.
check=
full=
[ $# -eq 0 ] && full=1
for arg in "$@"; do
    case $arg in
        *_defconfig) check=config ;;
        all) full=1 ;;
    esac
done
if [ -n "$full" ]; then
    check=kernel
    # Buildroot copies web/ only once; start the package afresh so edits count.
    run sh -c 'if grep -qs "^BR2_PACKAGE_TS201_WEB=y" /output/.config; then
        make O=/output BR2_DL_DIR=/dl BR2_EXTERNAL=/src ts201-web-dirclean >/dev/null; fi'
fi

run make O=/output BR2_DL_DIR=/dl $external "$@"

# Kconfig drops options with unmet dependencies without failing; fail here.
if [ -n "$check" ]; then
    run sh /src/scripts/check-config.sh "$check"
fi
