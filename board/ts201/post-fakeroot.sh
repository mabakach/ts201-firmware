#!/bin/sh
# The accounts change with the configuration, the root file system does not:
# keep the accounts of the system aside and link to the generated files.
set -e
for file in passwd group; do
    mv "$1/etc/$file" "$1/etc/$file.system"
    ln -s "/run/ts201/$file" "$1/etc/$file"
done

# The time zone is a setting, too.
ln -sfn /run/ts201/localtime "$1/etc/localtime"

# Which services avahi announces changes with the configuration.
rm -rf "$1/etc/avahi/services"
ln -s /run/ts201/avahi-services "$1/etc/avahi/services"

# ksmbd keeps the ID of the server here and replaces the file by renaming, so
# the whole directory has to be writable and kept. S60ksmbd creates it.
rm -rf "$1/etc/ksmbd"
ln -s /config/ksmbd "$1/etc/ksmbd"

# What the info page shows: version, build time and the packages.
here=$(dirname "$0")
revision=${TS201_REVISION:+ ($TS201_REVISION)}
mkdir -p "$1/usr/share/ts201"
# Not the flags of the make that runs this script.
env -u MAKEFLAGS -u MFLAGS -u MAKELEVEL make -s --no-print-directory -C /buildroot O="$BASE_DIR" show-info > "$BUILD_DIR/ts201-info.json"
python3 "$here/release.py" "$(cat "$here/../../VERSION")$revision" "$(date -u '+%Y-%m-%d %H:%M UTC')" "$BR2_VERSION" \
    < "$BUILD_DIR/ts201-info.json" > "$1/usr/share/ts201/release"
