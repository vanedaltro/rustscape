#!/bin/sh
# Builds the project of bindings/c/sample with nothing but a packed C and C++
# library:
#
#     sh xtask/try/library.sh ARCHIVE
#
# It uses CMake if it is there, and `make` with `pkg-config` if they are.
set -eu

root=$(cd "$(dirname "$0")/../.." && pwd)
archive=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
place=$(mktemp -d "${TMPDIR:-/tmp}/rustscape.XXXXXX")
trap 'rm -rf "$place"' EXIT
cp -R "$root/bindings/c/sample" "$place/sample"
cd "$place"
sh "$root/xtask/try/unpack.sh" "$archive" .
library=$(echo "$place"/rustscape-c-*)
[ -s "$library/share/doc/rustscape/licences.txt" ] || {
    echo "error: the licences of the parts are missing" >&2
    exit 1
}

tried=
if command -v cmake >/dev/null; then
    prefix=$library
    if command -v cygpath >/dev/null; then
        prefix=$(cygpath --mixed "$library")
        PATH="$library/bin:$PATH"
    fi
    cmake -S sample -B with-cmake -DCMAKE_PREFIX_PATH="$prefix" -DCMAKE_BUILD_TYPE=Release
    cmake --build with-cmake --config Release
    for name in heater heater_static heater_cpp; do
        program=$(find with-cmake -type f \( -name "$name" -o -name "$name.exe" \) | head -n 1)
        "$program"
    done
    tried="CMake"
fi
# Some computers have a `pkg-config` that does not start.
if command -v make >/dev/null && pkg-config --version >/dev/null 2>&1; then
    PKG_CONFIG_PATH="$library/lib/pkgconfig" make -C sample check BUILD="$place/with-make"
    tried="$tried make"
fi
[ -n "$tried" ] || {
    echo "error: there is neither CMake nor make with pkg-config" >&2
    exit 1
}
echo "$(basename "$archive") works with:$tried"
