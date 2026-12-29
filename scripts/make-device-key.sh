#!/bin/sh
# Create the SSH key that may log in to the RAM system of the device, and put its
# public half into the local overlay. Neither is ever committed.
set -eu
local=$(cd "$(dirname "$0")/.." && pwd)/local
mkdir -p "$local/ssh" "$local/overlay/root/.ssh"
# The build container must be able to read the overlay; only the key stays private.
chmod 700 "$local/ssh"
chmod 755 "$local/overlay" "$local/overlay/root" "$local/overlay/root/.ssh"
[ -f "$local/ssh/id_ed25519" ] ||
    ssh-keygen -q -t ed25519 -N "" -C ts201-device -f "$local/ssh/id_ed25519"
cp "$local/ssh/id_ed25519.pub" "$local/overlay/root/.ssh/authorized_keys"
chmod 644 "$local/overlay/root/.ssh/authorized_keys"
echo "key: $local/ssh/id_ed25519"
