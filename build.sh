#!/bin/sh
# Run Buildroot inside a container.
#   ./build.sh <make target...>   run make with this repo as BR2_EXTERNAL
#   ./build.sh shell              open a shell in the build container
#   ./build.sh run <command...>   run a command in the build container
set -eu

repo=$(cd "$(dirname "$0")" && pwd)
min_mem=${TS201_MIN_MEM_BYTES:-7500000000}

mem=$(podman info --format '{{.Host.MemTotal}}')
if [ "$mem" -lt "$min_mem" ]; then
    echo "error: not enough memory in podman VM ($mem bytes, need $min_mem)" >&2
    exit 1
fi

podman build --quiet -t ts201-build -f "$repo/build/Containerfile" "$repo/build" >/dev/null

tty=
[ -t 0 ] && [ -t 1 ] && tty=-t

run() {
    exec podman run --rm -i $tty \
        -v "$repo":/src:ro \
        -v ts201-output:/output \
        -v ts201-dl:/dl \
        ts201-build "$@"
}

case "${1:-}" in
    shell) run bash ;;
    run) shift; run "$@" ;;
esac

external=
[ -f "$repo/external.desc" ] && external=BR2_EXTERNAL=/src
run make O=/output BR2_DL_DIR=/dl $external "$@"
