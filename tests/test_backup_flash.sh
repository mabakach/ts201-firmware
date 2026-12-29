#!/bin/sh
# Check backup-flash.sh against a fake ssh that serves partitions from files.
set -u
repo=$(cd "$(dirname "$0")/.." && pwd)
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
failed=0

check() {
    if [ "$2" = "$3" ]; then echo "PASS: $1"; else
        echo "FAIL: $1 (expected '$3', got '$2')"; failed=$((failed + 1)); fi
}

mkdir "$tmp/bin" "$tmp/device"
cat > "$tmp/bin/ssh" <<'FAKE'
#!/bin/sh
shift
case "$1" in
    "cat /proc/mtd") cat "$FAKE/proc_mtd" ;;
    "cat /dev/"*)
        name=${1#cat /dev/}; name=${name%ro}
        echo x >> "$FAKE/reads.$name"
        cat "$FAKE/$name"
        # A flaky device returns something else from the second read on.
        if [ "${FLAKY:-}" = "$name" ] && [ "$(wc -l < "$FAKE/reads.$name")" -gt 1 ]; then
            echo changed
        fi ;;
    "sha256sum /dev/"*)
        name=${1#sha256sum /dev/}; name=${name%ro}
        if [ "${BADSUM:-}" = "$name" ]; then echo "0000  -"; else
            shasum -a 256 < "$FAKE/$name"; fi ;;
    *) echo "unexpected command: $1" >&2; exit 99 ;;
esac
FAKE
chmod +x "$tmp/bin/ssh"

device() {
    rm -f "$tmp/device/"*
    echo 'dev:    size   erasesize  name' > "$tmp/device/proc_mtd"
    number=0
    # 2 MB, 12 MB, 1 MB, 256 KB, 128 KB, 640 KB
    for size in 2097152 12582912 1048576 262144 131072 655360; do
        printf 'mtd%d: %08x 00020000 "part%d"\n' $number $size $number >> "$tmp/device/proc_mtd"
        head -c $size /dev/zero | tr '\0' "$number" > "$tmp/device/mtd$number"
        number=$((number + 1))
    done
}

backup() {
    PATH="$tmp/bin:$PATH" FAKE="$tmp/device" sh "$repo/scripts/backup-flash.sh" root@nas "$1" 2>&1
}

device
out=$(backup "$tmp/good"); check "complete backup: exit" $? 0
check "flash.bin size" "$(wc -c < "$tmp/good/flash.bin" 2>/dev/null | tr -d ' ')" 16777216
check "flash.bin is the partitions in order" \
    "$(cat "$tmp/device/"mtd[0-5] | shasum)" "$(shasum < "$tmp/good/flash.bin")"
(cd "$tmp/good" && shasum -a 256 -c SHA256SUMS >/dev/null 2>&1)
check "SHA256SUMS verifies" $? 0
check "SHA256SUMS lists 7 files" "$(wc -l < "$tmp/good/SHA256SUMS" | tr -d ' ')" 7

before=$(shasum "$tmp/good/"*)
out=$(backup "$tmp/good"); check "existing backup: exit" $([ $? -ne 0 ] && echo nonzero) nonzero
check "existing backup: untouched" "$(shasum "$tmp/good/"*)" "$before"

device
head -c 1000 "$tmp/device/mtd3" > "$tmp/short" && mv "$tmp/short" "$tmp/device/mtd3"
out=$(backup "$tmp/short-dir"); check "short partition: exit" $([ $? -ne 0 ] && echo nonzero) nonzero
case $out in *mtd3*) r=named ;; *) r=$out ;; esac
check "short partition: named" "$r" named
check "short partition: no sums" "$([ -e "$tmp/short-dir/SHA256SUMS" ] && echo there)" ""

device
out=$(FLAKY=mtd2 backup "$tmp/flaky"); check "second read differs: exit" $([ $? -ne 0 ] && echo nonzero) nonzero
case $out in *mismatch*) r=reported ;; *) r=$out ;; esac
check "second read differs: reported" "$r" reported

device
out=$(BADSUM=mtd1 backup "$tmp/badsum"); check "device sum differs: exit" $([ $? -ne 0 ] && echo nonzero) nonzero

device
sed -i.bak '/^mtd5:/d' "$tmp/device/proc_mtd"
out=$(backup "$tmp/fewer"); check "partitions do not add up to 16 MB: exit" $([ $? -ne 0 ] && echo nonzero) nonzero

# A failed run leaves nothing that blocks the next one.
device
out=$(backup "$tmp/flaky"); check "retry after a failure: exit" $? 0

echo "$failed check(s) failed"
[ $failed -eq 0 ]
