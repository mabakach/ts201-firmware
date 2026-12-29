#!/bin/sh
# Copy the whole flash of the TS-201 to this computer and verify the copy.
#   scripts/backup-flash.sh <ssh target> <directory>
# Only reads from the device. Exit 0 only if every partition was read twice with
# the same result, has the size the device reports and matches its checksum.
# SHA256SUMS is written last: a directory without it holds no backup.
set -eu

[ $# -eq 2 ] || { echo "usage: $0 <ssh target> <directory>" >&2; exit 2; }
target=$1
directory=$2
TOTAL=16777216

fail() {
    echo "error: $*" >&2
    exit 1
}

sum() {
    if command -v sha256sum > /dev/null; then sha256sum; else shasum -a 256; fi |
        cut -d ' ' -f 1
}

remote() {
    ssh "$target" "$1" < /dev/null
}

for existing in "$directory"/SHA256SUMS "$directory"/flash.bin "$directory"/mtd*.bin; do
    [ ! -e "$existing" ] || fail "$directory already holds a backup, nothing changed"
done
mkdir -p "$directory"
work=$(mktemp -d "$directory/.partial.XXXXXX")
trap 'rm -rf "$work"' EXIT

table=$(remote "cat /proc/mtd") || fail "cannot read /proc/mtd"
partitions=$(printf '%s\n' "$table" | sed -n 's/^\(mtd[0-9]*\): \([0-9a-fA-F]*\) .*/\1 \2/p')

total=0
while read -r name hex; do
    total=$((total + 0x$hex))
done <<END
$partitions
END
[ "$total" -eq $TOTAL ] || fail "partitions add up to $total bytes, expected $TOTAL"

files=
while read -r name hex; do
    size=$((0x$hex))
    file=$work/$name.bin
    echo "reading $name ($size bytes)"
    remote "cat /dev/${name}ro" > "$file" || fail "$name: read failed"
    got=$(($(wc -c < "$file")))
    [ "$got" -eq "$size" ] || fail "$name: $got bytes read, expected $size"
    first=$(sum < "$file")
    second=$(remote "cat /dev/${name}ro" | sum)
    [ "$first" = "$second" ] || fail "$name: mismatch between two reads"
    device=$(remote "sha256sum /dev/${name}ro" | cut -d ' ' -f 1)
    [ "$first" = "$device" ] || fail "$name: mismatch with the checksum on the device"
    files="$files $name.bin"
done <<END
$partitions
END

cd "$work"
# shellcheck disable=SC2086  # file names without spaces, in partition order
cat $files > flash.bin
for file in $files flash.bin; do
    echo "$(sum < "$file")  $file"
done > SHA256SUMS
# shellcheck disable=SC2086
mv $files flash.bin ..
mv SHA256SUMS ..
echo "backup complete in $directory"
