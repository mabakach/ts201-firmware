#!/bin/sh
# A wrong fallback value must stop the build. Runs in the build container.
export PATH=/output/host/bin:$PATH CARGO_HOME=/tmp/cargo
for var in TS201_FALLBACK_ADDRESS TS201_FALLBACK_GATEWAY TS201_FALLBACK_DNS; do
    out=$(env "$var=abc" cargo build --quiet --offline --locked \
        --manifest-path /src/web/Cargo.toml --target-dir /tmp/target 2>&1) &&
        { echo "FAIL: build accepted $var=abc"; exit 1; }
    echo "$out" | grep -q "$var: not an address" || { echo "FAIL: $out"; exit 1; }
    echo "PASS: $var=abc stops the build"
done
