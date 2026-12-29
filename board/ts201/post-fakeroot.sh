#!/bin/sh
# The accounts change with the configuration, the root file system does not:
# keep the accounts of the system aside and link to the generated files.
set -e
for file in passwd group; do
    mv "$1/etc/$file" "$1/etc/$file.system"
    ln -s "/run/ts201/$file" "$1/etc/$file"
done
