#!/bin/sh
# Fetches descriptions of three robots for the comparison in public_robots.rs.
# They are not stored in this project: everything goes into the given
# directory, which must not be below the repository. `sh fetch.sh DIRECTORY`
#
# All come from one commit of example-robot-data, BSD 3-clause:
# - UR5, an arm of Universal Robots, from ROS-Industrial, BSD.
# - Solo 12, a walking robot of the Open Dynamic Robot Initiative, BSD.
# - Panda, an arm of Franka Emika, Apache 2.0.
set -eu

if [ $# -ne 1 ]; then
    echo "usage: sh fetch.sh DIRECTORY" >&2
    exit 2
fi
mkdir -p "$1"
place=$(cd "$1" && pwd -P)
repository=$(cd "$(dirname "$0")/../../../.." && pwd -P)
case "$place/" in
"$repository"/*)
    echo "$place is below the repository, where robots may not be stored" >&2
    rmdir "$place" 2>/dev/null || true
    exit 2
    ;;
esac
source=https://raw.githubusercontent.com/Gepetto/example-robot-data/6249cab1cdffa4fadb9a53dda964a50d79c5eaaf/robots

# fetch NAME SHA256 PATH
fetch() {
    file="$place/$1"
    if [ ! -f "$file" ]; then
        echo "fetching $3"
        curl --fail --silent --show-error --location --output "$file.part" "$source/$3"
        mv "$file.part" "$file"
    fi
    found=$(shasum -a 256 "$file" | cut -d ' ' -f 1)
    if [ "$found" != "$2" ]; then
        rm "$file"
        echo "$1 is not the file that was checked: its SHA-256 is $found" >&2
        exit 1
    fi
}

fetch ur5.urdf cede880fc2a987ef9dd23bbcda3e0ad1e7b1df8b58d638d100cfbff8ebc806cb \
    ur_description/urdf/ur5_robot.urdf
fetch solo12.urdf d200b04281c30544bb38fec2cc42c9284d45ff960c1380120b373abc5345aaa5 \
    solo_description/robots/solo12.urdf
fetch panda.urdf 63792d2679f22c4e41cda2c4d9d903644e628970ad0656b9eec8485113941555 \
    panda_description/urdf/panda.urdf
echo "RUSTSCAPE_ROBOTS=$place cargo test -p rustscape-multibody --test public_robots -- --ignored"
