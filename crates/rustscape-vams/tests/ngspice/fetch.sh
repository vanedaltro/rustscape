#!/bin/sh
# Fetches ngspice, OpenVAF and compact models, and builds ngspice, for the
# comparison in main.rs. Nothing of it belongs to this project or is stored in
# it: everything goes into the given directory, which must not be below the
# repository. `sh fetch.sh DIRECTORY`
#
# - ngspice 47: BSD licence, with parts under others; see its COPYING.
# - OpenVAF 23.5.0: GPL 3. It is only run as a program, never linked or read.
#   It comes with the library of LLVM 16, Apache 2 with exceptions.
# - PSP 104: free to use, copy and change; see NOTICE.txt and its files.
# - BSIM4 in Verilog-A: there is no official text; Berkeley published C, which
#   ngspice contains. This one is a translation by others under CC BY-NC 4.0,
#   which forbids commercial use. It is fetched only with ACCEPT_NONCOMMERCIAL=1.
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
    echo "$place is below the repository, where models may not be stored" >&2
    rmdir "$place" 2>/dev/null || true
    exit 2
    ;;
esac

# fetch NAME SHA256 ADDRESS
fetch() {
    mkdir -p "$place/download"
    file="$place/download/$1"
    if [ ! -f "$file" ]; then
        echo "fetching $3"
        curl --fail --silent --show-error --location --output "$file.part" "$3"
        mv "$file.part" "$file"
    fi
    found=$(shasum -a 256 "$file" | cut -d ' ' -f 1)
    if [ "$found" != "$2" ]; then
        rm "$file"
        echo "$1 is not the file that was checked: its SHA-256 is $found" >&2
        exit 1
    fi
}

# unpack NAME DIRECTORY
unpack() {
    if [ ! -d "$place/$2" ]; then
        rm -rf "$place/$2.part"
        mkdir -p "$place/$2.part"
        tar -xzf "$place/download/$1" -C "$place/$2.part"
        mv "$place/$2.part" "$place/$2"
    fi
}

fetch ngspice.tar.gz 894e649651f1838a14095e5a5439e7d3aa63e87ede14d283173fda4fcdef675f \
    https://sourceforge.net/projects/ngspice/files/ng-spice-rework/47/ngspice-47.tar.gz/download
if [ ! -x "$place/ngspice/bin/ngspice" ]; then
    unpack ngspice.tar.gz ngspice-source
    echo "building ngspice, which takes some minutes; see $place/ngspice.log"
    (
        cd "$place/ngspice-source/ngspice-47"
        ./configure --prefix="$place/ngspice" --without-x --disable-debug --disable-openmp \
            --with-readline=no CFLAGS=-O2
        make -j "${JOBS:-2}"
        make install
    ) >"$place/ngspice.log" 2>&1 || {
        tail -n 20 "$place/ngspice.log" >&2
        exit 1
    }
fi

fetch psp.tar.gz 9ccb4549c5a92d78c95e9da981eac6ba76fd5a84e3264b10a468f950173b776b \
    https://www.cea.fr/cea-tech/leti/pspsupport/Documents/Level%20104/PSP104.0_vacode.tar.gz
unpack psp.tar.gz models/psp

case "$(uname -s)-$(uname -m)" in
Darwin-arm64)
    releases=https://github.com/JuliaBinaryWrappers
    fetch openvaf.tar.gz f464cf0729d740574bd9045369e3a505e208eaeecfa69b0b246be404e63c3188 \
        "$releases/OpenVAF_jll.jl/releases/download/OpenVAF-v23.5.0%2B2/OpenVAF.v23.5.0.aarch64-apple-darwin.tar.gz"
    fetch llvm.tar.gz fae9032b3ef2dc7a75e0928da5492465bc58c3ddef8ae2b913bfdf971e5c4c7f \
        "$releases/libLLVM_jll.jl/releases/download/libLLVM-v16.0.6%2B7/libLLVM.v16.0.6.aarch64-apple-darwin-llvm_version%2B16.tar.gz"
    unpack openvaf.tar.gz openvaf
    unpack llvm.tar.gz llvm
    mkdir -p "$place/openvaf/lib" "$place/tools"
    cp "$place/llvm/lib/libLLVM.dylib" "$place/openvaf/lib/"
    # The linker is called without the system library, which macOS demands.
    cat >"$place/tools/ld" <<'END'
#!/bin/sh
exec /usr/bin/ld "$@" -syslibroot "$(/usr/bin/xcrun --show-sdk-path)" -lSystem
END
    cat >"$place/tools/openvaf" <<END
#!/bin/sh
PATH="$place/tools:\$PATH" exec "$place/openvaf/bin/openvaf" "\$@"
END
    chmod +x "$place/tools/ld" "$place/tools/openvaf"
    ;;
*)
    echo "no OpenVAF is known for this system: put a program or link at $place/tools/openvaf" >&2
    ;;
esac

if [ "${ACCEPT_NONCOMMERCIAL:-0}" = 1 ]; then
    fetch bsim4.va d1dad67afd5bf8a33ab6a1ce0d9683940cc3f7b88a784035cb5f6136c458d487 \
        https://raw.githubusercontent.com/dwarning/VA-Models/8dc84bd94179c491241f519b525f29fda431d517/code/bsim4/vacode/bsim4.va
    mkdir -p "$place/models/bsim4"
    cp "$place/download/bsim4.va" "$place/models/bsim4/bsim4.va"
else
    echo "BSIM4 is left out: its Verilog-A may not be used commercially (CC BY-NC 4.0)." >&2
    echo "Set ACCEPT_NONCOMMERCIAL=1 if that suits you." >&2
fi
