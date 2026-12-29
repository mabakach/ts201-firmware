#!/bin/sh
# build.sh must refuse to run when the VM has too little memory.
cd "$(dirname "$0")/.." || exit 1
out=$(TS201_MIN_MEM_BYTES=999999999999 ./build.sh help 2>&1)
status=$?
[ "$status" -eq 1 ] || { echo "FAIL: status $status"; exit 1; }
echo "$out" | grep -q "not enough memory" || { echo "FAIL: $out"; exit 1; }
echo PASS
