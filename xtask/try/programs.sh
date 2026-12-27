#!/bin/sh
# Tries the packed command line and language server as somebody without Rust
# would:
#
#     sh xtask/try/programs.sh ARCHIVE
#
# It needs nothing but the usual small programs of a system. The first example
# has to give the numbers of docs/install.md.
set -eu

root=$(cd "$(dirname "$0")/../.." && pwd)
archive=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
place=$(mktemp -d "${TMPDIR:-/tmp}/rustscape.XXXXXX")
trap 'rm -rf "$place"' EXIT
cd "$place"
case $archive in
*.zip) unzip -q "$archive" ;;
*) tar -xzf "$archive" ;;
esac
cd rustscape-*

# Nothing of the computer that built it may help: no variables, and only the
# directories of the system.
clean() {
    env -i PATH=/usr/bin:/bin HOME="$place" TMPDIR="$place" TEMP="$place" SYSTEMROOT="${SYSTEMROOT:-}" "$@"
}

fail() {
    echo "error: $1" >&2
    exit 1
}

version=$(basename "$PWD" | cut -d - -f 2)
[ "$(clean ./bin/rustscape --version | tr -d '\r')" = "rustscape $version" ] || fail "another version"
[ "$(clean ./bin/rustscape-lsp --version | tr -d '\r')" = "rustscape-lsp $version" ] ||
    fail "another version of the language server"

# The command and the table after it, as the page shows them.
page=$(tr -d '\r' <"$root/docs/install.md")
command=$(printf '%s\n' "$page" | sed -n 's/^\$ rustscape run /run /p')
wanted=$(printf '%s\n' "$page" | awk '/^\$ rustscape run /{on=1; next} /^```/{on=0} on')
[ -n "$command" ] && [ -n "$wanted" ] || fail "docs/install.md has no example"
found=$(eval "clean ./bin/rustscape $command" | tr -d '\r')
# The last digits can differ between systems.
short() {
    printf '%s\n' "$1" | awk -F, 'NR == 1 {print; next} {printf "%.3f,%.3f\n", $1, $2}'
}
[ "$(short "$found")" = "$(short "$wanted")" ] || fail "the first example gave
$found
instead of
$wanted"

# The library for units is found beside the program, and its licences go along.
clean ./bin/rustscape export examples/motor.scape -o motor.fmu
grep -aq 'documentation/licenses/[a-z]' motor.fmu || fail "the unit has no licences"
clean ./bin/rustscape run motor.fmu --stop "0.5 s" >unit.csv
[ "$(wc -l <unit.csv)" -gt 2 ] || fail "the exported unit gave no results"

say() {
    printf 'Content-Length: %s\r\n\r\n%s' "${#1}" "$1"
}
{
    say '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"capabilities":{}}}'
    say '{"jsonrpc":"2.0","method":"initialized","params":{}}'
    say '{"jsonrpc":"2.0","id":2,"method":"shutdown"}'
    say '{"jsonrpc":"2.0","method":"exit"}'
} | clean ./bin/rustscape-lsp >answer.txt
grep -q "\"version\":\"$version\"" answer.txt || fail "the language server did not answer"

grep -q 'Permission is hereby granted' LICENSE || fail "there is no licence"
grep -q '^flatbuffers ' licences.txt || fail "the licences of the parts are missing"
for program in bin/*.exe; do
    if [ -f "$program" ] && grep -aqi 'vcruntime[0-9]*\.dll' "$program"; then
        fail "$program needs a library that is not on every computer"
    fi
done
echo "$(basename "$archive") works"
