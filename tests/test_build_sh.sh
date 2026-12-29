#!/bin/sh
# Checks of build.sh. A fake podman records the calls, so nothing is built.
cd "$(dirname "$0")/.." || exit 1

# build.sh must refuse to run when the VM has too little memory.
out=$(TS201_MIN_MEM_BYTES=999999999999 ./build.sh help 2>&1)
status=$?
[ "$status" -eq 1 ] || { echo "FAIL: status $status"; exit 1; }
echo "$out" | grep -q "not enough memory" || { echo "FAIL: $out"; exit 1; }

fake=$(mktemp -d) || exit 1
trap 'rm -rf "$fake"' EXIT
cat > "$fake/podman" <<'FAKE'
#!/bin/sh
case $1 in
    info) echo 9000000000 ;;
    run)
        echo "$*" >> "$FAKE_LOG"
        case $* in *check-config*) exit "${FAKE_CHECK_STATUS:-0}" ;; esac
        ;;
esac
FAKE
chmod +x "$fake/podman"
export FAKE_LOG="$fake/log"

build() {
    : > "$FAKE_LOG"
    PATH="$fake:$PATH" ./build.sh "$@" >/dev/null 2>&1
}

# A dropped option must fail the build, not only the tests.
for target in ts201_qemu_defconfig all ""; do
    export FAKE_CHECK_STATUS=1
    build $target &&
        { echo "FAIL: build '$target' succeeded despite a dropped option"; exit 1; }
    export FAKE_CHECK_STATUS=0
    build $target || { echo "FAIL: build '$target' failed"; exit 1; }
done

# The kernel .config is stale or absent after defconfig alone.
build ts201_qemu_defconfig
grep -q "check-config.sh kernel" "$FAKE_LOG" &&
    { echo "FAIL: kernel check after defconfig"; exit 1; }
build all
grep -q "check-config.sh kernel" "$FAKE_LOG" ||
    { echo "FAIL: no kernel check after all"; exit 1; }

# Buildroot copies web/ only once, so a full build must start it afresh.
grep -q "ts201-web-dirclean" "$FAKE_LOG" ||
    { echo "FAIL: all does not rebuild ts201-web"; exit 1; }

# TS201_OUTPUT selects the output volume, so the device build keeps its own.
export TS201_OUTPUT=probe
build all
unset TS201_OUTPUT
grep -q -- "-v probe:/output" "$FAKE_LOG" ||
    { echo "FAIL: TS201_OUTPUT ignored"; exit 1; }
grep -q -- "-v ts201-output:/output" "$FAKE_LOG" &&
    { echo "FAIL: default volume used despite TS201_OUTPUT"; exit 1; }

echo PASS
