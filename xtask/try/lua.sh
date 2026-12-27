#!/bin/sh
# Tries a packed module for Lua as somebody without Rust and without this
# repository would: only its file, in an empty folder.
#
#     sh xtask/try/lua.sh ARCHIVE INTERPRETER [SCENARIO]
#
# With a file for SCENARIO it also writes there what all languages compute.
set -eu
archive=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
interpreter=$2
root=$(cd "$(dirname "$0")/../.." && pwd)
place=$(mktemp -d "${TMPDIR:-/tmp}/rustscape.XXXXXX")
trap 'rm -rf "$place"' EXIT
case $archive in
*.zip) unzip -q "$archive" -d "$place" ;;
*) tar -xzf "$archive" -C "$place" ;;
esac
folder=$(echo "$place"/*)
test -s "$folder/licences.txt"
test -s "$folder/LICENSE"
case $(uname -s) in
MINGW* | MSYS* | CYGWIN*)
    LUA_CPATH="$(cygpath --windows "$folder")\\?.dll" ;;
*) LUA_CPATH="$folder/?.so" ;;
esac
export LUA_CPATH
cd "$root"
"$interpreter" crates/rustscape-lua/tests/run.lua
if [ $# -gt 2 ]; then
    mkdir -p "$(dirname "$3")"
    "$interpreter" crates/rustscape-lua/examples/scenario.lua "$3"
fi
echo "the module works"
