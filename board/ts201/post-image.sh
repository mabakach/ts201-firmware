#!/bin/sh
# The update package for the web interface, next to the images it is made of.
set -eu
images=$1
here=$(dirname "$0")

# The release file is written into the copy of the target the images are made
# from, so read it from the system image itself.
release=$BUILD_DIR/ts201-release
"$HOST_DIR/bin/unsquashfs" -cat "$images/rootfs.squashfs" usr/share/ts201/release > "$release"
# "version<tab>0.2.0 (abc1234)": the file name takes the number only.
version=$(awk -F '\t' '$1 == "version" { split($2, word, " "); print word[1] }' "$release")

rm -f "$images"/ts201-*.update
python3 "$here/mkupdate.py" "$images/cuImage.ts201-nas" "$images/rootfs.squashfs" \
    "$release" "$images/ts201-$version.update"
