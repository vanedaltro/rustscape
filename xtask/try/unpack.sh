#!/bin/sh
# Unpacks an archive into a folder that exists:
#
#     sh xtask/try/unpack.sh ARCHIVE FOLDER
#
# Not every Windows has `unzip`, but its own `tar` reads such files too. The
# `tar` that comes with a shell for Windows does not.
set -eu

case $1 in
*.zip)
    if command -v unzip >/dev/null; then
        unzip -q "$1" -d "$2"
    else
        "${SYSTEMROOT:?there is no program for zip files}/System32/tar.exe" -xf "$1" -C "$2"
    fi ;;
*) tar -xzf "$1" -C "$2" ;;
esac
